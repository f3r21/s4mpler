//! The Song and its Song Entries, as the engine plays them.

use crate::Pattern;
use crate::pattern::FineTicks;

/// How many times a Song Entry plays its Pattern, from 1 to 99.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeats(u8);

impl Repeats {
    /// `count` times, or `None` unless `count` is from 1 to 99.
    pub const fn new(count: u8) -> Option<Self> {
        if count >= 1 && count <= 99 {
            Some(Self(count))
        } else {
            None
        }
    }
}

/// One Pattern and how many times it repeats in the Song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongEntry {
    pub pattern: Pattern,
    pub repeats: Repeats,
}

/// Patterns that play back to back, once. Built off the audio thread (ADR-0005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    /// In the order they play.
    pub entries: Vec<SongEntry>,
}

impl Song {
    /// Gives the Song the repeats of `other`, or returns `false` when the two don't have as
    /// many entries.
    pub(crate) fn take_repeats_of(&mut self, other: &Self) -> bool {
        if self.entries.len() != other.entries.len() {
            return false;
        }
        for (entry, other) in self.entries.iter_mut().zip(&other.entries) {
            entry.repeats = other.repeats;
        }
        true
    }

    /// How long the Song plays: the Pattern of each entry as many times as it repeats.
    pub(crate) fn length(&self) -> FineTicks {
        self.entries
            .iter()
            .flat_map(|entry| std::iter::repeat_n(entry.pattern.length(), entry.repeats.0.into()))
            .fold(FineTicks::ZERO, |length, pass| length + pass)
    }
}

/// What the engine reports about the Song: where it plays, or that it ended by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongProgress {
    /// The Song plays.
    Playing {
        /// The index of the Song Entry that plays, in the Song as [`Engine::play_song`] got
        /// it: entries moved or removed since don't change it.
        ///
        /// [`Engine::play_song`]: crate::Engine::play_song
        entry: usize,
        /// Which of the entry's repeats plays, counted from 1.
        repeat: u8,
    },
    /// The Song ended by itself, after its last entry.
    Ended,
}

/// Where playback is in a Song.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SongPosition {
    /// The index of the Song Entry that plays; past the last one, the Song is over.
    entry: usize,
    /// The passes of that entry that are over.
    passes: u8,
}

impl SongPosition {
    /// The start of the entry at index `entry`.
    pub(crate) fn new(entry: usize) -> Self {
        Self { entry, passes: 0 }
    }

    /// The Pattern of `song` that plays here, or `None` once the Song is over.
    pub(crate) fn pattern(self, song: &Song) -> Option<&Pattern> {
        Some(&song.entries.get(self.entry)?.pattern)
    }

    /// The report that the Song plays here.
    pub(crate) fn progress(self) -> SongProgress {
        SongProgress::Playing {
            entry: self.entry,
            repeat: self.passes + 1,
        }
    }

    /// Goes on to the next pass of `song`: of the same entry while it repeats, then of the
    /// next one.
    pub(crate) fn start_next_pass(&mut self, song: &Song) {
        self.passes += 1;
        if let Some(entry) = song.entries.get(self.entry)
            && self.passes == entry.repeats.0
        {
            self.entry += 1;
            self.passes = 0;
        }
    }
}
