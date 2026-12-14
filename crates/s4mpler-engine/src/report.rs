//! What the engine reports to another thread without a lock: where playback is, and when each
//! Pad press and release sounded.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering, fence};

use crate::{OutputFrame, PadId, PatternTime, TickCount};

/// Pad presses and releases kept for an [`EngineMonitor`] that has not read them yet: more
/// than both hands play in several seconds.
const PRESS_CAPACITY: usize = 256;
/// Playback reports kept: the last one is read, and a reader that the audio thread overtakes
/// reads again, so it needs room for a few more while it reads.
const PLAYBACK_CAPACITY: usize = 4;

/// Where playback was at the last frame of the last buffer [`Engine::process`] rendered.
///
/// [`Engine::process`]: crate::Engine::process
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaybackReport {
    /// How many playback commands the engine had applied, wrapping: calls of
    /// [`Engine::play_pattern`], [`Engine::count_in_pattern`], [`Engine::play_song`],
    /// [`Engine::queue_pattern`], [`Engine::queue_song`] and [`Engine::stop_playback`], those
    /// that changed nothing included. While it is not the number sent, the report is from
    /// before the last of them.
    ///
    /// [`Engine::play_pattern`]: crate::Engine::play_pattern
    /// [`Engine::count_in_pattern`]: crate::Engine::count_in_pattern
    /// [`Engine::play_song`]: crate::Engine::play_song
    /// [`Engine::queue_pattern`]: crate::Engine::queue_pattern
    /// [`Engine::queue_song`]: crate::Engine::queue_song
    /// [`Engine::stop_playback`]: crate::Engine::stop_playback
    pub commands: u32,
    /// `None` when nothing plays.
    pub position: Option<PlaybackPosition>,
}

/// Where the Count-in, the Pattern or the Song that plays is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaybackPosition {
    pub stage: PlaybackStage,
    /// Which pass since playback started sounds, counted from 1; 0 during the Count-in.
    pub pass: u32,
    /// The time in that pass of the last rendered frame; during the Count-in, the time until
    /// the first pass, negative.
    pub time: PatternTime,
    /// The last rendered frame, counted from the first one the engine rendered.
    pub reached_at: OutputFrame,
    /// Whether a queued Pattern or Song still waits for the next pass to start.
    pub queued: bool,
}

/// What plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStage {
    /// The Count-in.
    CountIn {
        /// The beat of the bar that clicked last, counted from 1.
        beat: u8,
    },
    /// A Pattern, in a loop.
    Pattern,
    /// The Song.
    Song,
}

/// When a Pad was pressed or released while a Pattern or its Count-in played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressReport {
    /// [`PlaybackReport::commands`] when the engine applied the press or the release.
    pub commands: u32,
    pub pad: PadId,
    pub action: PressAction,
    /// When it sounded, from the start of the pass [`PressReport::pass`]. It is negative in
    /// the Count-in, and past the end of that pass for a Pad released in a later one.
    pub time: PatternTime,
    /// The pass it sounded in, as [`PlaybackPosition::pass`] counts them. A release has the
    /// pass its Pad was pressed in, unless that was before playback started.
    pub pass: u32,
    /// The length of that pass, also when the Pattern was edited during it. In the Count-in,
    /// the length of the Pattern due to play first.
    ///
    /// For a press in the Count-in or at the first frame of a pass, a Pattern queued right
    /// after it can still change that length: the release has the one that plays.
    pub pass_length: TickCount,
}

/// What happened to a Pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressAction {
    Pressed,
    Released,
}

/// The [`EngineMonitor`] was read too late: this many of the oldest Pad presses and releases
/// were dropped to make room for new ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0} Pad presses and releases were dropped before they were read")]
pub struct DroppedPresses(pub u64);

/// Reads what an [`Engine`] reports, from any thread and without a lock.
///
/// [`Engine`]: crate::Engine
#[derive(Debug)]
pub struct EngineMonitor {
    reports: Arc<Reports>,
    /// The number of the next press or release to read.
    next_press: u64,
}

impl EngineMonitor {
    /// Reads `reports`, with the presses and releases from now on.
    pub(crate) fn new(reports: Arc<Reports>) -> Self {
        Self {
            next_press: reports.presses.written(),
            reports,
        }
    }

    /// The last playback report; that nothing plays before the first buffer.
    #[must_use]
    pub fn playback(&self) -> PlaybackReport {
        loop {
            let Some(last) = self.reports.playback.written().checked_sub(1) else {
                return PlaybackReport::default();
            };
            // Overwritten meanwhile only if several buffers were rendered since: a newer
            // report is there.
            if let Some(words) = self.reports.playback.read(last) {
                return PlaybackReport::from_words(words);
            }
        }
    }

    /// The oldest press or release not read yet, if any; call it until it returns `None`.
    ///
    /// # Errors
    ///
    /// When presses or releases were dropped because they were not read in time. The next call
    /// goes on with the oldest one left.
    pub fn next_press(&mut self) -> Result<Option<PressReport>, DroppedPresses> {
        let written = self.reports.presses.written();
        if self.next_press == written {
            return Ok(None);
        }
        let oldest = written.saturating_sub(PRESS_CAPACITY as u64);
        if self.next_press < oldest {
            let dropped = oldest - self.next_press;
            self.next_press = oldest;
            return Err(DroppedPresses(dropped));
        }
        let words = self.reports.presses.read(self.next_press);
        self.next_press += 1;
        // Not there only if a new one just took its place.
        words
            .map(|words| Some(PressReport::from_words(words)))
            .ok_or(DroppedPresses(1))
    }
}

/// What the engine writes for every [`EngineMonitor`].
#[derive(Debug, Default)]
pub(crate) struct Reports {
    playback: Ring<PLAYBACK_CAPACITY, 6>,
    presses: Ring<PRESS_CAPACITY, 6>,
}

impl Reports {
    /// Reports where playback is.
    pub(crate) fn report_playback(&self, report: &PlaybackReport) {
        self.playback.write(report.to_words());
    }

    /// Reports a press or a release, in place of the oldest one when the queue is full.
    pub(crate) fn report_press(&self, report: &PressReport) {
        self.presses.write(report.to_words());
    }
}

impl PlaybackReport {
    fn to_words(self) -> [u64; 6] {
        let commands = u64::from(self.commands);
        let Some(position) = self.position else {
            return [commands, 0, 0, 0, 0, 0];
        };
        // 0 is for nothing playing. The Count-in's beats are from 1 on.
        let stage = match position.stage {
            PlaybackStage::Pattern => 1,
            PlaybackStage::Song => 2,
            PlaybackStage::CountIn { beat } => 2 + u64::from(beat),
        };
        [
            commands,
            stage,
            u64::from(position.pass),
            position.time.0.to_bits(),
            position.reached_at.0,
            u64::from(position.queued),
        ]
    }

    fn from_words([commands, stage, pass, time, reached_at, queued]: [u64; 6]) -> Self {
        let stage = match stage {
            0 => None,
            1 => Some(PlaybackStage::Pattern),
            2 => Some(PlaybackStage::Song),
            beat => Some(PlaybackStage::CountIn {
                beat: (beat - 2) as u8,
            }),
        };
        Self {
            commands: commands as u32,
            position: stage.map(|stage| PlaybackPosition {
                stage,
                pass: pass as u32,
                time: PatternTime(f64::from_bits(time)),
                reached_at: OutputFrame(reached_at),
                queued: queued != 0,
            }),
        }
    }
}

impl PressReport {
    fn to_words(self) -> [u64; 6] {
        [
            u64::from(self.commands),
            self.pad.index() as u64,
            u64::from(self.action == PressAction::Released),
            self.time.0.to_bits(),
            u64::from(self.pass),
            u64::from(self.pass_length.0),
        ]
    }

    fn from_words([commands, pad, released, time, pass, pass_length]: [u64; 6]) -> Self {
        Self {
            commands: commands as u32,
            pad: PadId::from_index(pad as usize),
            action: if released == 0 {
                PressAction::Pressed
            } else {
                PressAction::Released
            },
            time: PatternTime(f64::from_bits(time)),
            pass: pass as u32,
            pass_length: TickCount(pass_length as u32),
        }
    }
}

/// The last `CAPACITY` entries, of `WORDS` words each, that one thread wrote for others to
/// read. Writing never waits for a reader: it overwrites the oldest entry, and the reader
/// finds out.
#[derive(Debug)]
struct Ring<const CAPACITY: usize, const WORDS: usize> {
    /// Entries whose writing has started.
    started: AtomicU64,
    /// Entries written.
    written: AtomicU64,
    /// Entry `n` is at `n % CAPACITY`.
    entries: [[AtomicU64; WORDS]; CAPACITY],
}

impl<const CAPACITY: usize, const WORDS: usize> Default for Ring<CAPACITY, WORDS> {
    fn default() -> Self {
        Self {
            started: AtomicU64::new(0),
            written: AtomicU64::new(0),
            entries: [const { [const { AtomicU64::new(0) }; WORDS] }; CAPACITY],
        }
    }
}

impl<const CAPACITY: usize, const WORDS: usize> Ring<CAPACITY, WORDS> {
    /// Adds an entry. Only one thread may write.
    fn write(&self, words: [u64; WORDS]) {
        let number = self.written.load(Ordering::Relaxed);
        self.started.store(number + 1, Ordering::Relaxed);
        // Whoever reads one of the words below also sees that this entry was started.
        fence(Ordering::Release);
        for (slot, word) in self.entry(number).iter().zip(words) {
            slot.store(word, Ordering::Relaxed);
        }
        self.written.store(number + 1, Ordering::Release);
    }

    /// How many entries were written so far.
    fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    /// The entry `number`, which [`Ring::written`] counted, or `None` when a newer one took
    /// its place.
    fn read(&self, number: u64) -> Option<[u64; WORDS]> {
        let words = self.entry(number).each_ref();
        let words = words.map(|word| word.load(Ordering::Relaxed));
        // Pairs with the fence in `write`: if any word is of a newer entry, `started` counts it.
        fence(Ordering::Acquire);
        (self.started.load(Ordering::Relaxed) <= number + CAPACITY as u64).then_some(words)
    }

    fn entry(&self, number: u64) -> &[AtomicU64; WORDS] {
        &self.entries[(number % CAPACITY as u64) as usize]
    }
}
