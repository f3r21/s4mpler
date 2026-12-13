//! The Song and its Song Entries, as the engine plays them.

use crate::Pattern;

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

/// A Song as it plays.
#[derive(Debug)]
pub(crate) struct SongPlayer {
    /// Kept when playback stops, until the next Song that starts hands it back.
    pub(crate) song: Song,
    /// The index of the Song Entry that plays; past the last one, the Song is over.
    entry: usize,
    /// The passes of that entry that are over.
    passes: u8,
}

impl SongPlayer {
    /// `song` at the start of its entry at index `from`.
    pub(crate) fn new(song: Song, from: usize) -> Self {
        Self {
            song,
            entry: from,
            passes: 0,
        }
    }

    /// The Pattern of the current pass, or `None` once the Song is over.
    pub(crate) fn pattern(&self) -> Option<&Pattern> {
        Some(&self.song.entries.get(self.entry)?.pattern)
    }

    /// Goes on to the next pass: of the same entry while it repeats, then of the next one.
    pub(crate) fn start_next_pass(&mut self) {
        self.passes += 1;
        if let Some(entry) = self.song.entries.get(self.entry)
            && self.passes == entry.repeats.0
        {
            self.entry += 1;
            self.passes = 0;
        }
    }
}
