//! The audio output: the engine running in a cpal output stream.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Context as _;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{FromSample, SampleFormat, SizedSample, SupportedStreamConfigRange};
use s4mpler_engine::{
    Engine, EngineMonitor, FrameCount, MAX_VOICES, Metronome, PAD_COUNT, PadId, PadSettings, Pads,
    Pattern, PatternTime, PlaybackPosition, PressReport, ProjectTempo, SampleRate, Song,
    SongProgress, StereoBuffer, TickCount, Velocity,
};

use crate::settings::{BufferSize, Settings};

/// The rate the app prefers when the user hasn't chosen one.
const PREFERRED_SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);
/// The sample rates the Settings window offers, when the device supports them.
const OFFERED_SAMPLE_RATES: [SampleRate; 6] = [
    SampleRate::from_hz(44_100),
    SampleRate::from_hz(48_000),
    SampleRate::from_hz(88_200),
    SampleRate::from_hz(96_000),
    SampleRate::from_hz(176_400),
    SampleRate::from_hz(192_000),
];
/// The name shown for a device that doesn't report one.
const UNNAMED_DEVICE: &str = "Unnamed device";
/// The channel count the engine renders; devices with others get a converted copy.
const ENGINE_CHANNELS: u16 = 2;
/// How hard a key or a click plays a Pad: the app has no way to play softer or louder.
const PLAYED_VELOCITY: Velocity = Velocity::new(100).expect("100 is from 1 to 127");
/// Pad and playback commands waiting for the audio thread; a full queue drops new ones.
const COMMAND_QUEUE_CAPACITY: usize = 192;
/// The room in that queue that Pad commands leave to playback commands: Pads played while the
/// device stalls must not cost a Stop.
const PLAYBACK_RESERVE: usize = 64;
/// Source commands waiting for the audio thread; a full queue drops new ones.
const SOURCE_QUEUE_CAPACITY: usize = 64;
/// Chop swaps waiting for the audio thread: room for every Pad's Chop to change twice
/// before the audio thread runs.
const CHOP_QUEUE_CAPACITY: usize = 2 * PAD_COUNT;
/// Chops waiting to be dropped by the UI: one per swap the UI sent since it last
/// drained the queue, plus the replaced Chops the engine kept while Voices faded out
/// with them, at most one per Voice, stolen ones included.
const RELEASED_CHOP_QUEUE_CAPACITY: usize = CHOP_QUEUE_CAPACITY + 2 * MAX_VOICES;
/// Patterns waiting to be dropped by the UI: one per command the UI sent since it last
/// drained the queue, plus the two the engine holds, the playing and the queued one.
const RELEASED_PATTERN_QUEUE_CAPACITY: usize = COMMAND_QUEUE_CAPACITY + 2;
/// Songs waiting to be dropped by the UI, counted as [`RELEASED_PATTERN_QUEUE_CAPACITY`] is.
const RELEASED_SONG_QUEUE_CAPACITY: usize = COMMAND_QUEUE_CAPACITY + 2;
/// Stream errors waiting to be logged; a full queue drops new ones.
const ERROR_QUEUE_CAPACITY: usize = 64;
/// Frames the engine renders per step of the audio callback, into a buffer on the
/// stack; a longer device buffer takes several steps.
const RENDER_STEP_FRAMES: usize = 256;

/// What the UI asks of the engine's Pads, sent through a lock-free queue (ADR-0005).
#[derive(Clone, Copy, Debug)]
pub enum PadCommand {
    /// Starts a Voice of the Pad, at velocity 100.
    Press(PadId),
    /// Starts the release of the Pad's Voices if it is a Gate Pad.
    Release(PadId),
    /// Fades out every Voice of the Pad within 2 ms.
    Stop(PadId),
    /// Gives the Pad new Pad Settings, for the Voices it starts from then on.
    SetSettings(PadId, PadSettings),
}

/// A Pad's new Chop, at the engine rate, or `None` to take its Chop away: built on the UI
/// thread and swapped in by the audio thread (ADR-0005).
struct ChopSwap {
    pad: PadId,
    chop: Option<StereoBuffer>,
}

/// What the UI asks of the engine's Source player.
enum SourceCommand {
    /// Plays the Source, at the engine rate, from a frame.
    Play(Arc<StereoBuffer>, FrameCount),
    /// Stops the Source where it is.
    Stop,
}

/// What the UI asks of the engine's sequencer.
enum PlaybackCommand {
    /// Plays the Pattern in a loop from its start, at a tempo.
    PlayPattern(Pattern, ProjectTempo),
    /// Plays the Pattern the same way after a Count-in.
    CountInPattern(Pattern, ProjectTempo),
    /// Plays the Pattern from the end of the current pass.
    QueuePattern(Pattern),
    /// Plays the Song once from the Song Entry at an index, at a tempo.
    PlaySong(Song, usize, ProjectTempo),
    /// Plays the edited Patterns of the Song from the next pass.
    QueueSong(Song),
    /// Stops what plays.
    Stop,
    /// Goes on at another tempo.
    SetTempo(ProjectTempo),
    /// Turns the Metronome on or off and sets its volume.
    SetMetronome(Metronome),
}

/// A command for the Pads or the sequencer. Both kinds share one queue, so the engine applies
/// them in the order they were sent: a press sent after a play is in what that play started.
enum EngineCommand {
    Pad(PadCommand),
    Playback(PlaybackCommand),
}

/// What plays, as the last command sent says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Playing {
    Nothing,
    Pattern {
        /// After a Count-in, which may still play.
        counted_in: bool,
    },
    Song,
}

/// The last queued Pattern or Song that the engine started, as [`AudioOutput::started`]
/// reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started {
    /// The number [`AudioOutput::queue_pattern`] or [`AudioOutput::queue_song`] gave it.
    pub number: u32,
    /// The first pass it plays.
    pub pass: u32,
    /// Whether the device plays that pass already, by the stream's clock.
    pub heard: bool,
}

/// The Song report when the engine says nothing of the Song.
const SONG_SILENT: u32 = 0;
/// The Song report when the Song ended by itself.
const SONG_ENDED: u32 = 1;
/// The Song report of the first Song Entry; those of the others follow.
const SONG_ENTRY: u32 = 2;

const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// Bits of the Source report that hold the position, in frames at the engine rate.
const REPORT_POSITION_BITS: u32 = 40;
/// The bit of the Source report that says the Source plays.
const REPORT_PLAYING: u64 = 1 << REPORT_POSITION_BITS;
/// The Source report keeps the count of applied Source commands above this bit.
const REPORT_COUNT_SHIFT: u32 = REPORT_POSITION_BITS + 1;
/// The count of Source commands wraps at this value.
const COMMAND_COUNT_WRAP: u32 = 1 << (64 - REPORT_COUNT_SHIFT);

/// The shown Source's playback, as the audio thread last reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourcePlayback {
    /// The audio thread has not applied the last play or stop yet.
    Pending,
    /// The Source plays; the frame it reached, at the engine rate.
    Playing(FrameCount),
    /// The Source is stopped at this frame, at the engine rate.
    Stopped(FrameCount),
}

/// Where the Song is, as [`AudioOutput::song_progress`] reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongEntryProgress {
    /// The index of the Song Entry that plays, in the Song as it started.
    Playing(usize),
    /// The Song ended by itself.
    Ended,
}

/// What an output stream plays at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputConfig {
    /// The output device's name.
    pub device: String,
    /// The engine's sample rate.
    pub sample_rate: SampleRate,
    /// Frames per buffer; `None` when the device decides.
    pub buffer_frames: Option<u32>,
}

/// What the Settings window offers: every output device, and the sample rates and
/// buffer sizes of one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputChoices {
    /// The names of the host's output devices.
    pub devices: Vec<String>,
    /// The offered sample rates the device supports, lowest first.
    pub sample_rates: Vec<SampleRate>,
    /// The buffer sizes the device supports at its current sample rate.
    pub buffer_sizes: Vec<BufferSize>,
}

impl OutputChoices {
    /// The output devices of `host`, and the sample rates and buffer sizes of the device
    /// `config` plays on, at `config`'s rate. A device that can't be asked offers nothing;
    /// the reason is logged.
    pub fn of(host: &cpal::Host, config: &OutputConfig) -> Self {
        let devices = match host.output_devices() {
            Ok(devices) => devices.collect(),
            Err(err) => {
                tracing::warn!("can't list the output devices: {err}");
                Vec::new()
            }
        };
        let names = devices.iter().map(device_name).collect();
        let Some(device) = devices
            .iter()
            .find(|device| device_name(device) == config.device)
        else {
            return Self {
                devices: names,
                ..Self::default()
            };
        };
        let ranges = match writable_ranges(device) {
            Ok(ranges) => ranges,
            Err(err) => {
                tracing::warn!("{err:#}");
                Vec::new()
            }
        };
        let sample_rates = OFFERED_SAMPLE_RATES
            .into_iter()
            .filter(|rate| ranges.iter().any(|range| range.contains_rate(rate.hz())))
            .collect();
        let buffer_sizes = BufferSize::ALL
            .into_iter()
            .filter(|size| match best_range(&ranges, config.sample_rate.hz()) {
                Some(range) => match *range.buffer_size() {
                    cpal::SupportedBufferSize::Range { min, max } => {
                        (min..=max).contains(&size.frames())
                    }
                    cpal::SupportedBufferSize::Unknown => true,
                },
                None => false,
            })
            .collect();
        Self {
            devices: names,
            sample_rates,
            buffer_sizes,
        }
    }
}

/// A playing output stream, what it plays at, the queue that sends commands to its
/// engine and the queue its errors come back through.
pub struct AudioOutput {
    config: OutputConfig,
    commands: rtrb::Producer<EngineCommand>,
    source_commands: rtrb::Producer<SourceCommand>,
    /// Source commands sent, wrapping at [`COMMAND_COUNT_WRAP`].
    source_commands_sent: u32,
    /// Where the Source player is, packed by [`Renderer::report_source`].
    source_report: Arc<AtomicU64>,
    /// The instant on the stream's clock, in nanoseconds, at which the playing Source's
    /// frame 0 would have played: written with the report, for extrapolating it.
    source_origin: Arc<AtomicU64>,
    /// Sources the engine let go of, to drop here rather than on the audio thread.
    released_sources: rtrb::Consumer<Arc<StereoBuffer>>,
    /// Plays, queued Patterns and Songs, and stops sent, wrapping, as
    /// [`s4mpler_engine::PlaybackReport::commands`] counts them.
    playbacks_sent: u32,
    /// How many of them there were with the last play or stop.
    playback_changed: u32,
    /// What that made play: a Pattern until it is stopped, the Song also until the app saw it
    /// end ([`AudioOutput::song_progress`]).
    playing: Playing,
    /// The tempo last sent, with a play or alone.
    tempo: Option<ProjectTempo>,
    /// The Metronome last sent.
    metronome: Option<Metronome>,
    /// Patterns the engine let go of, to drop here rather than on the audio thread.
    released_patterns: rtrb::Consumer<Pattern>,
    /// Songs the engine let go of, to drop here rather than on the audio thread.
    released_songs: rtrb::Consumer<Song>,
    /// Where playback is, in frames of the engine's output.
    monitor: EngineMonitor,
    /// Which Pattern or Song the engine plays and since which pass, packed by
    /// [`Renderer::report_started`].
    started: Arc<AtomicU64>,
    /// The pass that `started` is up to date with, packed by [`Renderer::report_started`].
    started_through: Arc<AtomicU64>,
    /// Which Song Entry plays, packed by [`Renderer::report_song`].
    song_report: Arc<AtomicU64>,
    /// The output frame by which the Song ended, when the report says that it did: the end of
    /// the buffer it ended in.
    song_ended_at: Arc<AtomicU64>,
    /// The instant on the stream's clock, in nanoseconds, at which the engine's first
    /// output frame would have played: it places the monitor's frames on that clock.
    output_origin: Arc<AtomicU64>,
    chop_swaps: rtrb::Producer<ChopSwap>,
    /// Chops the engine let go of, to drop here rather than on the audio thread.
    released_chops: rtrb::Consumer<StereoBuffer>,
    errors: rtrb::Consumer<cpal::Error>,
    stream: cpal::Stream,
}

impl AudioOutput {
    /// Starts the engine on the output device of `host` that `settings` names, or the
    /// default one when it names none or one `host` doesn't have, at a configuration the
    /// device supports (see [`stream_config`]), playing the Pads `pads_at` gives for the
    /// device's rate: their Chops at that rate, built here, off the audio thread.
    pub fn open(
        host: &cpal::Host,
        settings: &Settings,
        pads_at: impl FnOnce(SampleRate) -> Pads,
    ) -> anyhow::Result<Self> {
        let device = output_device(host, settings.output_device.as_deref())?;
        let (config, sample_format) = stream_config(&device, settings)?;
        let name = device_name(&device);
        let described = format!(
            "{name} at {} Hz, {} channel(s) of {sample_format}, buffer {:?}",
            config.sample_rate, config.channels, config.buffer_size
        );
        tracing::info!("opening {described}");
        let sample_rate = SampleRate::from_hz(config.sample_rate);
        let engine = Engine::new(sample_rate, pads_at(sample_rate))?;
        let (commands, queue) = rtrb::RingBuffer::new(COMMAND_QUEUE_CAPACITY);
        let (source_commands, source_queue) = rtrb::RingBuffer::new(SOURCE_QUEUE_CAPACITY);
        // Each Play command releases at most one Source, so this never fills while the
        // UI drains it.
        let (released_sources_in, released_sources) = rtrb::RingBuffer::new(SOURCE_QUEUE_CAPACITY);
        let source_report = Arc::new(AtomicU64::new(0));
        let source_origin = Arc::new(AtomicU64::new(0));
        // Every Pattern sent comes back once, so this never fills while the UI drains it.
        let (released_patterns_in, released_patterns) =
            rtrb::RingBuffer::new(RELEASED_PATTERN_QUEUE_CAPACITY);
        let (released_songs_in, released_songs) =
            rtrb::RingBuffer::new(RELEASED_SONG_QUEUE_CAPACITY);
        let monitor = engine.monitor();
        let started = Arc::new(AtomicU64::new(0));
        let started_through = Arc::new(AtomicU64::new(0));
        let song_report = Arc::new(AtomicU64::new(0));
        let song_ended_at = Arc::new(AtomicU64::new(0));
        let output_origin = Arc::new(AtomicU64::new(0));
        let (chop_swaps, chop_swap_queue) = rtrb::RingBuffer::new(CHOP_QUEUE_CAPACITY);
        let (released_chops_in, released_chops) =
            rtrb::RingBuffer::new(RELEASED_CHOP_QUEUE_CAPACITY);
        let engine_monitor = engine.monitor();
        let renderer = Renderer {
            engine,
            chop_swaps: chop_swap_queue,
            released_chops: released_chops_in,
            commands: queue,
            source_commands: source_queue,
            source_commands_applied: 0,
            source_report: Arc::clone(&source_report),
            source_origin: Arc::clone(&source_origin),
            released_sources: released_sources_in,
            released_patterns: released_patterns_in,
            released_songs: released_songs_in,
            monitor: engine_monitor,
            started: Arc::clone(&started),
            started_through: Arc::clone(&started_through),
            song_report: Arc::clone(&song_report),
            song_ended_at: Arc::clone(&song_ended_at),
            frames_rendered: 0,
            output_origin: Arc::clone(&output_origin),
            channels: usize::from(config.channels),
            sample_rate: u128::from(config.sample_rate),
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
        let buffer_frames = match config.buffer_size {
            cpal::BufferSize::Fixed(frames) => Some(frames),
            cpal::BufferSize::Default => None,
        };
        Ok(Self {
            config: OutputConfig {
                device: name,
                sample_rate,
                buffer_frames,
            },
            commands,
            source_commands,
            source_commands_sent: 0,
            source_report,
            source_origin,
            released_sources,
            playbacks_sent: 0,
            playback_changed: 0,
            playing: Playing::Nothing,
            tempo: None,
            metronome: None,
            released_patterns,
            released_songs,
            monitor,
            started,
            started_through,
            song_report,
            song_ended_at,
            output_origin,
            chop_swaps,
            released_chops,
            errors,
            stream,
        })
    }

    /// What audio plays at, as the status line shows it: the device, its rate and the
    /// frames per buffer the stream really uses, e.g. `Speakers · 48 kHz · 128`.
    pub fn status(&self) -> String {
        let OutputConfig {
            device,
            sample_rate,
            buffer_frames,
        } = &self.config;
        let rate = crate::import::format_rate(sample_rate.hz());
        let frames = self.stream.buffer_size().ok().or(*buffer_frames);
        match frames {
            Some(frames) => format!("{device} · {rate} · {frames}"),
            None => format!("{device} · {rate}"),
        }
    }

    /// What the stream plays at.
    pub fn config(&self) -> &OutputConfig {
        &self.config
    }

    /// The rate the engine renders at: the device's.
    pub fn sample_rate(&self) -> SampleRate {
        self.config.sample_rate
    }

    /// Whether the queue has room for a Pad command beside [`PLAYBACK_RESERVE`]. Only the UI
    /// fills it, so [`AudioOutput::send`] still finds that room.
    pub fn has_pad_room(&self) -> bool {
        self.commands.slots() > PLAYBACK_RESERVE
    }

    /// Sends `command` to the engine, which applies it before the next buffer it
    /// renders. Returns whether the queue had room for it beside [`PLAYBACK_RESERVE`].
    pub fn send(&mut self, command: PadCommand) -> bool {
        let sent = self.has_pad_room() && self.commands.push(EngineCommand::Pad(command)).is_ok();
        if !sent {
            tracing::warn!("engine command queue full; {command:?} not sent");
        }
        sent
    }

    /// Whether the Chop queue has room for a Chop. Only the UI fills it, so
    /// [`AudioOutput::set_chop`] still finds that room.
    pub fn has_chop_room(&self) -> bool {
        !self.chop_swaps.is_full()
    }

    /// Gives `pad` the Chop `chop`, at the engine rate, or takes its Chop away with
    /// `None`, from the next buffer the engine renders; the Pad's sounding Voices fade
    /// out over 2 ms. The Chop it replaces comes back, once nothing plays it, to be
    /// dropped here, off the audio thread (ADR-0005).
    pub fn set_chop(&mut self, pad: PadId, chop: Option<StereoBuffer>) {
        self.drop_released();
        if self.chop_swaps.push(ChopSwap { pad, chop }).is_err() {
            tracing::warn!("engine Chop queue full; the Chop of Pad {pad} is not swapped");
        }
    }

    /// Plays `source`, at the engine rate, from frame `from` of it, in place of any
    /// Source playing.
    pub fn play_source(&mut self, source: Arc<StereoBuffer>, from: FrameCount) {
        self.send_source(SourceCommand::Play(source, from));
    }

    /// Stops the Source where it is.
    pub fn stop_source(&mut self) {
        self.send_source(SourceCommand::Stop);
    }

    fn send_source(&mut self, command: SourceCommand) {
        self.drop_released();
        if self.source_commands.push(command).is_err() {
            tracing::warn!("engine Source queue full; command dropped");
            return;
        }
        self.source_commands_sent = (self.source_commands_sent + 1) % COMMAND_COUNT_WRAP;
    }

    /// Where the Source player is: while it plays, the frame the device plays now by
    /// the stream's clock, extrapolated from the last buffer the device asked for;
    /// once it stopped, where it stopped.
    pub fn source_playback(&mut self) -> SourcePlayback {
        self.drop_released();
        let report = self.source_report.load(Ordering::Acquire);
        if (report >> REPORT_COUNT_SHIFT) as u32 != self.source_commands_sent {
            return SourcePlayback::Pending;
        }
        let position = FrameCount((report & (REPORT_PLAYING - 1)) as usize);
        if report & REPORT_PLAYING == 0 {
            return SourcePlayback::Stopped(position);
        }
        // Read after the report's Acquire: at least as new as the report.
        let origin = u128::from(self.source_origin.load(Ordering::Relaxed));
        let elapsed = self.stream.now().as_nanos().saturating_sub(origin);
        let rate = u128::from(self.config.sample_rate.hz());
        let frames = (elapsed * rate + NANOS_PER_SECOND / 2) / NANOS_PER_SECOND;
        SourcePlayback::Playing(FrameCount(frames as usize))
    }

    /// Plays `pattern` in a loop at `tempo`, from its start at the next buffer the engine
    /// renders, in place of what plays.
    pub fn play_pattern(&mut self, pattern: Pattern, tempo: ProjectTempo) {
        if self.send_playback(PlaybackCommand::PlayPattern(pattern, tempo)) {
            self.count_change(Playing::Pattern { counted_in: false });
            self.tempo = Some(tempo);
        }
    }

    /// [`AudioOutput::play_pattern`] after a Count-in in the Time Signature of `pattern`.
    pub fn count_in_pattern(&mut self, pattern: Pattern, tempo: ProjectTempo) {
        if self.send_playback(PlaybackCommand::CountInPattern(pattern, tempo)) {
            self.count_change(Playing::Pattern { counted_in: true });
            self.tempo = Some(tempo);
        }
    }

    /// Plays `song` once at `tempo`, from its Song Entry at index `from`, at the next buffer
    /// the engine renders, in place of what plays. `song` has an entry there: the engine never
    /// reports the end of a Song with nothing to play. Returns whether it could be sent.
    pub fn play_song(&mut self, song: Song, from: usize, tempo: ProjectTempo) -> bool {
        let sent = self.send_playback(PlaybackCommand::PlaySong(song, from, tempo));
        if sent {
            self.count_change(Playing::Song);
            self.tempo = Some(tempo);
        }
        sent
    }

    /// Counts the play or the stop just sent, after which `playing` plays.
    fn count_change(&mut self, playing: Playing) {
        self.playbacks_sent = self.playbacks_sent.wrapping_add(1);
        self.playback_changed = self.playbacks_sent;
        self.playing = playing;
    }

    /// Plays `pattern` from the end of the pass that plays, in place of any that still waits
    /// then (M2-AC-14). Returns the number [`AudioOutput::started`] knows it by, or `None`
    /// when it can't be sent.
    pub fn queue_pattern(&mut self, pattern: Pattern) -> Option<u32> {
        self.send_queued(PlaybackCommand::QueuePattern(pattern))
    }

    /// Plays the edited Patterns of `song` from the next pass of the Song that plays. `song`
    /// has the entries that Song started with, in the same order
    /// ([`s4mpler_engine::Engine::queue_song`]). Returns what [`AudioOutput::queue_pattern`]
    /// does.
    pub fn queue_song(&mut self, song: Song) -> Option<u32> {
        self.send_queued(PlaybackCommand::QueueSong(song))
    }

    fn send_queued(&mut self, command: PlaybackCommand) -> Option<u32> {
        self.send_playback(command).then(|| {
            self.playbacks_sent = self.playbacks_sent.wrapping_add(1);
            self.playbacks_sent
        })
    }

    /// The last queued Pattern or Song that the engine started. One that was never queued, as
    /// from [`AudioOutput::play_pattern`], has a number that no queued one has.
    pub fn started(&self) -> Option<Started> {
        let started = self.started.load(Ordering::Acquire);
        let (number, pass) = ((started >> u32::BITS) as u32, started as u32);
        // Read after it, so at least as new.
        let report = self.monitor.playback();
        let position = report.position?;
        let heard = position.pass > pass || self.time_now(&position)? >= 0.0;
        (self.is_of_this_playback(number) && self.is_of_this_playback(report.commands)).then_some(
            Started {
                number,
                pass,
                heard,
            },
        )
    }

    /// The last pass of what plays that [`AudioOutput::started`] is up to date with, when read
    /// after this: a queued Pattern or Song that started in that pass or before is in what it
    /// says, unless one started since. `None` until the engine has rendered what plays.
    ///
    /// [`AudioOutput::rendered`] can be ahead: the engine reports a pass before the audio
    /// thread publishes what started in it.
    pub fn started_through(&self) -> Option<u32> {
        let through = self.started_through.load(Ordering::Acquire);
        let (commands, pass) = ((through >> u32::BITS) as u32, through as u32);
        self.is_of_this_playback(commands).then_some(pass)
    }

    /// Where playback was at the last frame the engine rendered, heard or not; `None` until it
    /// has started what plays.
    pub fn rendered(&self) -> Option<PlaybackPosition> {
        let report = self.monitor.playback();
        report
            .position
            .filter(|_| self.is_of_this_playback(report.commands))
    }

    /// The oldest press or release of a Pad not returned yet that sounded since the last play
    /// or stop, while a Pattern or its Count-in played; call it until it returns `None`.
    pub fn next_press(&mut self) -> Option<PressReport> {
        loop {
            match self.monitor.next_press() {
                Ok(Some(press)) if self.is_of_this_playback(press.commands) => return Some(press),
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(dropped) => tracing::warn!("{dropped}"),
            }
        }
    }

    /// Which Song Entry the device plays, by the stream's clock, or that the Song ended.
    /// `None` when there is nothing new to say: the engine has not started the Song yet, or
    /// what it reports is not heard yet. Once this says that the Song ended, nothing
    /// plays any more.
    pub fn song_progress(&mut self) -> Option<SongEntryProgress> {
        if self.playing != Playing::Song {
            return None;
        }
        let report = self.song_report.load(Ordering::Acquire);
        // One of the Song before must not end this one.
        if !self.is_of_this_playback((report >> u32::BITS) as u32) {
            return None;
        }
        match report as u32 {
            SONG_SILENT => None,
            SONG_ENDED => {
                // Read after the report's Acquire: the frame written with it.
                let ended_at = self.song_ended_at.load(Ordering::Relaxed);
                if self.frames_since(ended_at) < 0 {
                    return None;
                }
                self.playing = Playing::Nothing;
                Some(SongEntryProgress::Ended)
            }
            entry => {
                // Read after it, so at least as new.
                let position = self.monitor.playback().position?;
                let heard = position.pass == 1 || self.time_now(&position)? >= 0.0;
                heard.then_some(SongEntryProgress::Playing((entry - SONG_ENTRY) as usize))
            }
        }
    }

    /// Whether the engine counted `commands` after it applied the last play or stop. A queued
    /// Pattern it has yet to apply changes nothing about where playback is.
    fn is_of_this_playback(&self, commands: u32) -> bool {
        let pending = self.playbacks_sent.wrapping_sub(commands);
        pending <= self.playbacks_sent.wrapping_sub(self.playback_changed)
    }

    /// Stops the Pattern or the Song: every Voice a Hit started enters release (M2-AC-24).
    pub fn stop_playback(&mut self) {
        if self.send_playback(PlaybackCommand::Stop) {
            self.count_change(Playing::Nothing);
        }
    }

    /// Whether a Pattern or the Song plays.
    pub fn plays(&self) -> bool {
        self.playing != Playing::Nothing
    }

    /// Whether a Pattern or its Count-in plays, from [`AudioOutput::play_pattern`] or
    /// [`AudioOutput::count_in_pattern`] until another play or [`AudioOutput::stop_playback`].
    pub fn pattern_plays(&self) -> bool {
        matches!(self.playing, Playing::Pattern { .. })
    }

    /// Whether the Song plays, from [`AudioOutput::play_song`] until another play,
    /// [`AudioOutput::stop_playback`], or [`AudioOutput::song_progress`] says it ended.
    pub fn song_plays(&self) -> bool {
        self.playing == Playing::Song
    }

    /// Makes the engine play at `tempo` from its next buffer. Does nothing when it does
    /// already, so the app calls it every frame.
    pub fn set_tempo(&mut self, tempo: ProjectTempo) {
        if self.tempo != Some(tempo) && self.send_playback(PlaybackCommand::SetTempo(tempo)) {
            self.tempo = Some(tempo);
        }
    }

    /// Makes the Metronome play as `metronome` from the next buffer. Does nothing when it
    /// does already, so the app calls it every frame.
    pub fn set_metronome(&mut self, metronome: Metronome) {
        if self.metronome != Some(metronome)
            && self.send_playback(PlaybackCommand::SetMetronome(metronome))
        {
            self.metronome = Some(metronome);
        }
    }

    /// Sends `command` and returns whether the queue had room for it.
    fn send_playback(&mut self, command: PlaybackCommand) -> bool {
        self.drop_released();
        let sent = self.commands.push(EngineCommand::Playback(command)).is_ok();
        if !sent {
            tracing::warn!("engine command queue full; playback command dropped");
        }
        sent
    }

    /// Where in the pass that sounds, `length` long, the device plays now by the stream's
    /// clock: the last position the engine reported, moved by the time between its frame and
    /// now. `None` while neither a Pattern nor the Song plays, during the Count-in, and until
    /// the engine has started it.
    pub fn pattern_position(&self, TickCount(length): TickCount) -> Option<PatternTime> {
        if self.count_in_time().is_some() {
            return None;
        }
        let report = self.monitor.playback();
        if !self.is_of_this_playback(report.commands) {
            return None;
        }
        let Some(position) = report.position else {
            return self.time_to_song_end(length);
        };
        let time = self.time_now(&position)?;
        if position.pass == 1 && time < 0.0 {
            // Rendered, but not heard yet.
            return Some(PatternTime(0.0));
        }
        // Before this pass, the end of the one before it is heard.
        let length = f64::from(length);
        let time = time.rem_euclid(length);
        // A time just short of zero rounds to the length itself.
        Some(PatternTime(if time < length { time } else { 0.0 }))
    }

    /// While the Count-in plays, the time the device plays now by the stream's clock: negative,
    /// as the first pass starts at zero, and −∞ until the engine has started the Count-in.
    pub fn count_in_time(&self) -> Option<PatternTime> {
        if self.playing != (Playing::Pattern { counted_in: true }) {
            return None;
        }
        let Some(position) = self.rendered() else {
            return Some(PatternTime(f64::NEG_INFINITY));
        };
        // The first pass may be rendered while the end of the Count-in is heard.
        let time = self.time_now(&position).filter(|_| position.pass <= 1)?;
        (time < 0.0).then_some(PatternTime(time))
    }

    /// Where in the Song's last pass, `length` ticks long, the device plays now, once the
    /// engine rendered its end; `None` when that end is heard too, and for anything else.
    fn time_to_song_end(&self, length: u32) -> Option<PatternTime> {
        let ended = self.song_report.load(Ordering::Acquire) as u32 == SONG_ENDED;
        if !ended || self.playing != Playing::Song {
            return None;
        }
        let ahead = self.frames_since(self.song_ended_at.load(Ordering::Relaxed));
        let seconds = ahead as f64 / f64::from(self.config.sample_rate.hz());
        let time = seconds * self.tempo?.ticks_per_second();
        (time < 0.0).then(|| PatternTime((f64::from(length) + time).max(0.0)))
    }

    /// The time the device plays now by the stream's clock, in ticks from the start of the
    /// pass of `position`: negative while that pass is rendered but not heard yet.
    fn time_now(&self, position: &PlaybackPosition) -> Option<f64> {
        let tempo = self.tempo?;
        // Negative when the buffers rendered last have not reached the output yet.
        let ahead = self.frames_since(position.reached_at.0);
        let rate = f64::from(self.config.sample_rate.hz());
        Some(position.time.0 + ahead as f64 / rate * tempo.ticks_per_second())
    }

    /// The frames from output frame `frame`, which a report told of, to the one the device
    /// plays now by the stream's clock: negative while `frame` is not heard yet.
    fn frames_since(&self, frame: u64) -> i128 {
        // Read after the report, which is published with Release: at least as new as it.
        let origin = i128::from(self.output_origin.load(Ordering::Relaxed));
        let elapsed = self.stream.now().as_nanos() as i128 - origin;
        let rate = i128::from(self.config.sample_rate.hz());
        let nanos = NANOS_PER_SECOND as i128;
        (elapsed * rate + nanos / 2).div_euclid(nanos) - i128::from(frame)
    }

    /// Drops the Sources, Patterns, Songs and Chops the engine let go of.
    pub fn drop_released(&mut self) {
        while self.released_songs.pop().is_ok() {}
        while self.released_patterns.pop().is_ok() {}
        while self.released_sources.pop().is_ok() {}
        while self.released_chops.pop().is_ok() {}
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
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| renderer.render(data, info),
        // cpal's CoreAudio host can call this on the audio thread (a processor
        // overload, a failed timestamp), so it only queues the error for
        // `AudioOutput::log_errors`, and leaks it when the queue is full: an error
        // with an owned message must not be freed there (ADR-0005).
        move |err| release(&mut errors, err),
        None,
    )
}

/// The engine as the audio callback drives it, with the commands for it and the
/// device's channel count.
struct Renderer {
    engine: Engine,
    chop_swaps: rtrb::Consumer<ChopSwap>,
    released_chops: rtrb::Producer<StereoBuffer>,
    commands: rtrb::Consumer<EngineCommand>,
    source_commands: rtrb::Consumer<SourceCommand>,
    /// Source commands applied, wrapping at [`COMMAND_COUNT_WRAP`].
    source_commands_applied: u32,
    source_report: Arc<AtomicU64>,
    source_origin: Arc<AtomicU64>,
    released_sources: rtrb::Producer<Arc<StereoBuffer>>,
    released_patterns: rtrb::Producer<Pattern>,
    released_songs: rtrb::Producer<Song>,
    monitor: EngineMonitor,
    started: Arc<AtomicU64>,
    started_through: Arc<AtomicU64>,
    song_report: Arc<AtomicU64>,
    song_ended_at: Arc<AtomicU64>,
    /// Frames the engine rendered, as [`s4mpler_engine::OutputFrame`] counts them.
    frames_rendered: u64,
    output_origin: Arc<AtomicU64>,
    channels: usize,
    /// The device's rate, in Hz.
    sample_rate: u128,
}

impl Renderer {
    /// Fills `data`, interleaved frames of `self.channels` samples, with the engine's
    /// output. A mono device gets the mean of left and right; a device with more than
    /// two channels gets left and right on its first two and silence on the others.
    ///
    /// Runs on the audio thread: no allocation, lock, I/O or logging (ADR-0005).
    fn render<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        info: &cpal::OutputCallbackInfo,
    ) {
        // A press sent after a swap plays the new Chop (#156). Only the commands waiting before
        // the swaps are read are applied, so every swap sent before one of them is applied
        // first. Commands sent after this count wait for the next buffer.
        let waiting = self.commands.slots();
        while let Ok(ChopSwap { pad, chop }) = self.chop_swaps.pop() {
            if let Some(old) = self.engine.set_chop(pad, chop) {
                // The queue holds what can come back between two drains by the UI.
                release(&mut self.released_chops, old);
            }
        }
        for _ in 0..waiting {
            let Ok(command) = self.commands.pop() else {
                break;
            };
            match command {
                EngineCommand::Pad(command) => self.apply_pad(command),
                EngineCommand::Playback(command) => self.apply_playback(command),
            }
        }
        while let Ok(command) = self.source_commands.pop() {
            match command {
                SourceCommand::Play(source, from) => {
                    if let Some(old) = self.engine.play_source(source, from) {
                        // The queue holds more than the UI ever leaves in it.
                        release(&mut self.released_sources, old);
                    }
                }
                SourceCommand::Stop => self.engine.stop_source(),
            }
            self.source_commands_applied = (self.source_commands_applied + 1) % COMMAND_COUNT_WRAP;
        }
        // The buffer's first frame plays at the playback instant.
        let playback = info.timestamp().playback.as_nanos();
        let origin_of = |frame: u64| {
            playback.saturating_sub(u128::from(frame) * NANOS_PER_SECOND / self.sample_rate) as u64
        };
        // Before the engine reports this buffer, so no report is newer than its origin.
        self.output_origin
            .store(origin_of(self.frames_rendered), Ordering::Relaxed);
        if let Some((true, FrameCount(position))) = self.engine.source_position() {
            self.source_origin
                .store(origin_of(position as u64), Ordering::Relaxed);
        }
        let mut stereo = [[0.0_f32; 2]; RENDER_STEP_FRAMES];
        for out in data.chunks_mut(RENDER_STEP_FRAMES * self.channels) {
            let stereo = &mut stereo[..out.len() / self.channels];
            self.engine.process(stereo);
            self.frames_rendered += stereo.len() as u64;
            self.report_started();
            self.report_song();
            while let Some(old) = self.engine.released_pattern() {
                release(&mut self.released_patterns, old);
            }
            while let Some(old) = self.engine.released_song() {
                release(&mut self.released_songs, old);
            }
            while let Some(old) = self.engine.released_chop() {
                // The queue holds what can come back between two drains by the UI.
                release(&mut self.released_chops, old);
            }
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
        self.report_source();
    }

    fn apply_pad(&mut self, command: PadCommand) {
        match command {
            PadCommand::Press(pad) => self.engine.press_pad(pad, PLAYED_VELOCITY),
            PadCommand::Release(pad) => self.engine.release_pad(pad),
            PadCommand::Stop(pad) => self.engine.stop_pad(pad),
            PadCommand::SetSettings(pad, settings) => self.engine.set_pad_settings(pad, settings),
        }
    }

    fn apply_playback(&mut self, command: PlaybackCommand) {
        match command {
            PlaybackCommand::PlayPattern(pattern, tempo) => {
                if let Some(old) = self.engine.play_pattern(pattern, tempo) {
                    // The queue holds more than the UI ever leaves in it.
                    release(&mut self.released_patterns, old);
                }
            }
            PlaybackCommand::CountInPattern(pattern, tempo) => {
                if let Some(old) = self.engine.count_in_pattern(pattern, tempo) {
                    release(&mut self.released_patterns, old);
                }
            }
            PlaybackCommand::QueuePattern(pattern) => {
                if let Some(old) = self.engine.queue_pattern(pattern) {
                    release(&mut self.released_patterns, old);
                }
            }
            PlaybackCommand::PlaySong(song, from, tempo) => {
                if let Some(old) = self.engine.play_song(song, from, tempo) {
                    release(&mut self.released_songs, old);
                }
            }
            PlaybackCommand::QueueSong(song) => {
                if let Some(old) = self.engine.queue_song(song) {
                    release(&mut self.released_songs, old);
                }
            }
            PlaybackCommand::Stop => self.engine.stop_playback(),
            PlaybackCommand::SetTempo(tempo) => self.engine.set_tempo(tempo),
            PlaybackCommand::SetMetronome(metronome) => self.engine.set_metronome(metronome),
        }
    }

    /// Publishes which Pattern or Song plays, for [`AudioOutput::started`]: the
    /// number of the command that played or queued it, above the pass it started in. Then the
    /// pass that is up to date with, for [`AudioOutput::started_through`]: the count of applied
    /// playback commands above the pass of the report. Called after every step, so one queued
    /// later never hides that this one started.
    fn report_started(&self) {
        let report = self.monitor.playback();
        let Some(position) = report.position else {
            return;
        };
        let number = u64::from(report.commands);
        // Nothing waits, so the last command applied is the one that plays.
        if !position.queued && self.started.load(Ordering::Relaxed) >> u32::BITS != number {
            let started = number << u32::BITS | u64::from(position.pass);
            self.started.store(started, Ordering::Release);
        }
        // A pass starts with nothing queued, so `started` tells of this one also while one is
        // queued. After it, so that what reads this first reads it at least as new.
        let through = number << u32::BITS | u64::from(position.pass);
        self.started_through.store(through, Ordering::Release);
    }

    /// Publishes where the Song is, for [`AudioOutput::song_progress`]: the count of applied
    /// playback commands, above the Song Entry that plays or that the Song ended.
    fn report_song(&self) {
        let progress = match self.engine.song_progress() {
            None => SONG_SILENT,
            Some(SongProgress::Ended) => SONG_ENDED,
            // A Song has far fewer entries.
            Some(SongProgress::Playing { entry, .. }) => SONG_ENTRY + entry as u32,
        };
        let ended = self.song_report.load(Ordering::Relaxed) as u32 == SONG_ENDED;
        if progress == SONG_ENDED && !ended {
            self.song_ended_at
                .store(self.frames_rendered, Ordering::Relaxed);
        }
        let commands = self.monitor.playback().commands;
        let report = u64::from(commands) << u32::BITS | u64::from(progress);
        self.song_report.store(report, Ordering::Release);
    }

    /// Publishes where the Source player is, for [`AudioOutput::source_playback`]: the
    /// count of applied Source commands, whether it plays, and its position.
    fn report_source(&self) {
        let (playing, FrameCount(position)) = self
            .engine
            .source_position()
            .unwrap_or((false, FrameCount(0)));
        let report = (u64::from(self.source_commands_applied) << REPORT_COUNT_SHIFT)
            | if playing { REPORT_PLAYING } else { 0 }
            | (position as u64 & (REPORT_PLAYING - 1));
        self.source_report.store(report, Ordering::Release);
    }
}

/// Hands `old` back to the UI thread through `queue`, to be freed there. When the queue
/// is full it is leaked rather than freed on the audio thread (ADR-0005).
fn release<T>(queue: &mut rtrb::Producer<T>, old: T) {
    if let Err(rtrb::PushError::Full(old)) = queue.push(old) {
        std::mem::forget(old);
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

/// The device's name, as the Settings window shows it and `settings.json` keeps it.
fn device_name(device: &cpal::Device) -> String {
    device.description().map_or_else(
        |_| UNNAMED_DEVICE.to_owned(),
        |description| description.name().to_owned(),
    )
}

/// The output device of `host` called `name`, or the default output device when `name`
/// is `None` or `host` has no device of that name.
fn output_device(host: &cpal::Host, name: Option<&str>) -> anyhow::Result<cpal::Device> {
    if let Some(name) = name {
        let named = host
            .output_devices()
            .context("list the output devices")?
            .find(|device| device_name(device) == name);
        match named {
            Some(device) => return Ok(device),
            None => tracing::warn!("{name} is not connected; using the default output device"),
        }
    }
    host.default_output_device()
        .context("there is no output device")
}

/// The configurations of `device` the app can write.
fn writable_ranges(device: &cpal::Device) -> anyhow::Result<Vec<SupportedStreamConfigRange>> {
    Ok(device
        .supported_output_configs()
        .with_context(|| format!("list the configurations of {}", device_name(device)))?
        .filter(|range| range.channels() > 0 && is_writable(range.sample_format()))
        .collect())
}

/// The configuration of `ranges` the engine plays best into at `rate`: stereo `f32`
/// when offered, otherwise the closest (stereo first, then `f32`).
fn best_range(
    ranges: &[SupportedStreamConfigRange],
    rate: u32,
) -> Option<&SupportedStreamConfigRange> {
    ranges
        .iter()
        .filter(|range| range.contains_rate(rate))
        .max_by_key(|range| {
            (
                range.channels() == ENGINE_CHANNELS,
                range.sample_format() == SampleFormat::F32,
            )
        })
}

/// A configuration `device` supports, and its sample format: the sample rate of
/// `settings` when the device offers it, otherwise 48 kHz when offered, otherwise the
/// device's default rate; the best channels and format at that rate (see
/// [`best_range`]); buffers of the size `settings` asks for, or the nearest size the
/// device allows, or the device's default when it doesn't say.
fn stream_config(
    device: &cpal::Device,
    settings: &Settings,
) -> anyhow::Result<(cpal::StreamConfig, cpal::SampleFormat)> {
    let ranges = writable_ranges(device)?;
    let preferred = [settings.sample_rate(), Some(PREFERRED_SAMPLE_RATE)]
        .into_iter()
        .flatten()
        .find_map(|rate| best_range(&ranges, rate.hz()).map(|range| (rate.hz(), range)));
    let (sample_rate, range) = match preferred {
        Some(found) => found,
        None => {
            let name = device_name(device);
            let rate = device
                .default_output_config()
                .with_context(|| format!("read the default configuration of {name}"))?
                .sample_rate();
            let range = best_range(&ranges, rate)
                .with_context(|| format!("{name} offers no PCM output at {rate} Hz"))?;
            (rate, range)
        }
    };
    let buffer_size = match *range.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(settings.buffer_size.frames().clamp(min, max))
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
