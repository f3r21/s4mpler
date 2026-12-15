//! Offline render: the engine driven by timed events instead of a device.

use std::time::Duration;

use crate::{
    Engine, EngineError, FrameCount, Metronome, OutputFrame, PadId, Pads, Pattern, ProjectTempo,
    SampleRate, Song, StereoBuffer, Velocity, audio::gain, engine::frames_in,
    pattern::PatternPosition,
};

/// The level under which a Mixdown's tail is quiet, in dBFS.
const QUIET_LEVEL: f32 = -90.0;
/// How long the tail of a Mixdown stays quiet before it ends.
const QUIET_TAIL_END: Duration = Duration::from_millis(100);
/// The longest tail of a Mixdown.
pub const MAX_MIXDOWN_TAIL: Duration = Duration::from_secs(10);
/// Frames per call to the engine in a Mixdown. The audio is the same at any buffer size.
const MIXDOWN_BUFFER: usize = 1_024;

/// Something that happens to a Pad, to the playing Pattern or Song or to the Metronome, at a
/// given output frame.
#[derive(Clone, Debug, PartialEq)]
pub enum PadEvent {
    /// `pad` is pressed at `velocity`: a Voice of it starts at `at`.
    Press {
        pad: PadId,
        velocity: Velocity,
        at: OutputFrame,
    },
    /// `pad` is released at `at`: the Voices its presses started enter release if it is a
    /// Gate Pad.
    Release { pad: PadId, at: OutputFrame },
    /// `pad` is stopped at `at`: every Voice of it fades out within 2 ms.
    Stop { pad: PadId, at: OutputFrame },
    /// `pad` gets the Chop `chop`, which must be at the render rate, at `at`, or loses
    /// its Chop with `None`: its sounding Voices fade out within 2 ms with the Chop
    /// they started with.
    SetChop {
        pad: PadId,
        chop: Option<StereoBuffer>,
        at: OutputFrame,
    },
    /// `pattern` is queued at `at`: it plays from the end of the current pass, or of the
    /// Count-in, in place of any Pattern queued before. At the frame a pass starts, it still
    /// makes that pass. Does nothing when no Pattern plays in a loop.
    QueuePattern { pattern: Pattern, at: OutputFrame },
    /// The Project Tempo becomes `tempo` at `at`: the playing Pattern or Song goes on from
    /// the exact position it reached. Does nothing when neither plays.
    SetTempo {
        tempo: ProjectTempo,
        at: OutputFrame,
    },
    /// The playing Pattern or Song stops at `at`, before its Hits at that frame: every Voice
    /// a Hit started enters release.
    StopPlayback { at: OutputFrame },
    /// `song` starts at `at` from its Song Entry at index `from`, at `tempo`, in place of any
    /// Pattern or Song that plays. It stops by itself after its last entry.
    PlaySong {
        song: Song,
        from: usize,
        tempo: ProjectTempo,
        at: OutputFrame,
    },
    /// The edited Patterns of `song` are queued at `at`, as [`Engine::queue_song`] does: they
    /// play from the next pass of the playing Song. At the frame a pass starts, they still
    /// make that pass. Does nothing when no Song plays.
    QueueSong { song: Song, at: OutputFrame },
    /// `pattern` starts at `at` with a Count-in, at `tempo`, in place of any Pattern or Song
    /// that plays.
    CountIn {
        pattern: Pattern,
        tempo: ProjectTempo,
        at: OutputFrame,
    },
    /// The Metronome plays as `metronome` from `at` on, a beat at that frame included.
    SetMetronome {
        metronome: Metronome,
        at: OutputFrame,
    },
}

impl PadEvent {
    fn at(&self) -> OutputFrame {
        match *self {
            Self::Press { at, .. }
            | Self::Release { at, .. }
            | Self::Stop { at, .. }
            | Self::SetChop { at, .. }
            | Self::QueuePattern { at, .. }
            | Self::SetTempo { at, .. }
            | Self::StopPlayback { at }
            | Self::PlaySong { at, .. }
            | Self::QueueSong { at, .. }
            | Self::CountIn { at, .. }
            | Self::SetMetronome { at, .. } => at,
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

/// What an offline render produced.
#[derive(Clone, Debug, PartialEq)]
pub struct OfflineRender {
    /// The rendered frames.
    pub audio: StereoBuffer,
    /// How many Chops replaced by [`PadEvent::SetChop`] the engine kept while Voices
    /// faded out with them, then handed back once nothing played them. A Chop that no
    /// Voice played when it was replaced is dropped at once and not counted.
    pub released_chops: usize,
    /// How many Patterns the engine handed back once a Pattern queued by
    /// [`PadEvent::QueuePattern`] played in their place, or because
    /// [`PadEvent::StopPlayback`], [`PadEvent::PlaySong`] or [`PadEvent::CountIn`] came while
    /// they were queued. A queued Pattern replaced before it played is dropped at once and
    /// not counted.
    pub released_patterns: usize,
    /// How many Songs the engine handed back once a Song queued by [`PadEvent::QueueSong`]
    /// played in their place, or because playback stopped or something else started while they
    /// were queued. A queued Song replaced before it played is dropped at once and not
    /// counted.
    pub released_songs: usize,
}

/// Renders `length` frames of `pads`, with `events` applied at their frames, through the
/// same processing as the audio device.
///
/// Events may come in any order. Chops, Patterns and Songs the engine lets go of are counted
/// and dropped here, off its processing, as the audio device's caller does (ADR-0005).
///
/// # Panics
///
/// If `settings.buffer_size` is zero.
pub fn render_offline(
    settings: RenderSettings,
    pads: &Pads,
    events: &[PadEvent],
) -> Result<OfflineRender, EngineError> {
    render(settings, pads, None, events)
}

/// [`render_offline`] with `pattern` playing in a loop at `tempo` beside `events`, from
/// the first frame. At the frame of a Hit, the events apply before the Hit starts.
///
/// # Panics
///
/// If `settings.buffer_size` is zero.
pub fn render_pattern_offline(
    settings: RenderSettings,
    pads: &Pads,
    pattern: &Pattern,
    tempo: ProjectTempo,
    events: &[PadEvent],
) -> Result<OfflineRender, EngineError> {
    render(settings, pads, Some((pattern, tempo)), events)
}

/// Renders the audio of a Mixdown of `pads` at `sample_rate`: `song` once at `tempo`, from its
/// first Song Entry, as [`Engine::play_song`] plays it, then the tail.
///
/// The Song ends by itself after its last entry, at the frame nearest to its end: looping
/// Voices and those of Gate Pads enter release, and the other Voices play out. The tail goes
/// on from there until the output has stayed below −90 dBFS on both channels for 100 ms, or
/// for 10 s at most.
///
/// # Errors
///
/// [`EngineError::SampleRateMismatch`] when a Chop of `pads` is not at `sample_rate`.
pub fn render_mixdown(
    sample_rate: SampleRate,
    pads: &Pads,
    song: Song,
    tempo: ProjectTempo,
) -> Result<StereoBuffer, EngineError> {
    let mut engine = Engine::new(sample_rate, pads.clone())?;
    let end = PatternPosition::new(song.length(), sample_rate);
    let frames = PatternPosition::ZERO.frames_until(end, tempo);
    let frames = usize::try_from(frames).expect("a Song's frames fit in memory");
    drop(engine.play_song(song, 0, tempo));
    let max_tail = frames_in(MAX_MIXDOWN_TAIL, sample_rate);
    // Room for the longest tail too, so that the tail never moves the Song's frames.
    let mut out = Vec::with_capacity(frames + max_tail);
    out.resize(frames, [0.0; 2]);
    for buffer in out.chunks_mut(MIXDOWN_BUFFER) {
        engine.process(buffer);
    }
    let quiet_level = gain(QUIET_LEVEL);
    let quiet_end = frames_in(QUIET_TAIL_END, sample_rate);
    let (mut tail, mut quiet) = (0, 0);
    let mut buffer = [[0.0; 2]; MIXDOWN_BUFFER];
    while tail < max_tail && quiet < quiet_end {
        let buffer = &mut buffer[..MIXDOWN_BUFFER.min(max_tail - tail)];
        engine.process(buffer);
        for frame in buffer.iter() {
            let is_quiet = frame.iter().all(|sample| sample.abs() < quiet_level);
            quiet = if is_quiet { quiet + 1 } else { 0 };
            out.push(*frame);
            tail += 1;
            if quiet == quiet_end {
                break;
            }
        }
    }
    Ok(StereoBuffer::new(sample_rate, out))
}

fn render(
    settings: RenderSettings,
    pads: &Pads,
    pattern: Option<(&Pattern, ProjectTempo)>,
    events: &[PadEvent],
) -> Result<OfflineRender, EngineError> {
    let (FrameCount(buffer_size), FrameCount(length)) = (settings.buffer_size, settings.length);
    assert!(buffer_size > 0, "buffer size must not be zero");
    let mut engine = Engine::new(settings.sample_rate, pads.clone())?;
    for event in events {
        if let PadEvent::SetChop {
            pad,
            chop: Some(chop),
            ..
        } = event
            && chop.sample_rate() != settings.sample_rate
        {
            return Err(EngineError::SampleRateMismatch {
                pad: *pad,
                chop: chop.sample_rate().hz(),
                engine: settings.sample_rate.hz(),
            });
        }
    }
    if let Some((pattern, tempo)) = pattern {
        drop(engine.play_pattern(pattern.clone(), tempo));
    }
    let mut events = events.to_vec();
    events.sort_by_key(|event| event.at());
    let mut events = events.into_iter().peekable();

    let mut out = vec![[0.0; 2]; length];
    let (mut released_chops, mut released_patterns, mut released_songs) = (0, 0, 0);
    // Renders `out`, then counts and drops what the engine let go of.
    let mut process = |engine: &mut Engine, out: &mut [[f32; 2]]| {
        engine.process(out);
        while let Some(old) = engine.released_chop() {
            drop(old);
            released_chops += 1;
        }
        if let Some(old) = engine.released_pattern() {
            drop(old);
            released_patterns += 1;
        }
        if let Some(old) = engine.released_song() {
            drop(old);
            released_songs += 1;
        }
    };
    for (index, buffer) in out.chunks_mut(buffer_size).enumerate() {
        let buffer_start = (index * buffer_size) as u64;
        // Events are sorted, so each one falls at or after `done` in this buffer.
        let mut done = 0;
        while let Some(event) = events.next_if(|e| e.at().0 < buffer_start + buffer.len() as u64) {
            let offset = (event.at().0 - buffer_start) as usize;
            process(&mut engine, &mut buffer[done..offset]);
            done = offset;
            match event {
                PadEvent::Press { pad, velocity, .. } => engine.press_pad(pad, velocity),
                PadEvent::Release { pad, .. } => engine.release_pad(pad),
                PadEvent::Stop { pad, .. } => engine.stop_pad(pad),
                PadEvent::SetChop { pad, chop, .. } => drop(engine.set_chop(pad, chop)),
                PadEvent::QueuePattern { pattern, .. } => drop(engine.queue_pattern(pattern)),
                PadEvent::SetTempo { tempo, .. } => engine.set_tempo(tempo),
                PadEvent::StopPlayback { .. } => engine.stop_playback(),
                PadEvent::PlaySong {
                    song, from, tempo, ..
                } => drop(engine.play_song(song, from, tempo)),
                PadEvent::QueueSong { song, .. } => drop(engine.queue_song(song)),
                PadEvent::CountIn { pattern, tempo, .. } => {
                    drop(engine.count_in_pattern(pattern, tempo));
                }
                PadEvent::SetMetronome { metronome, .. } => engine.set_metronome(metronome),
            }
        }
        process(&mut engine, &mut buffer[done..]);
    }
    Ok(OfflineRender {
        audio: StereoBuffer::new(settings.sample_rate, out),
        released_chops,
        released_patterns,
        released_songs,
    })
}
