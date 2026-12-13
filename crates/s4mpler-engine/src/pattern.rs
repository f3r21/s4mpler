//! Patterns, their Hits and the Project Tempo, as the engine plays them.

use crate::{PadId, SampleRate};

/// Ticks in a quarter note: the resolution of every position inside a Pattern.
const TICKS_PER_QUARTER: u32 = 960;

/// A position inside a Pattern, in ticks from its start: 960 to a quarter note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick(pub u32);

/// The meter of a Pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeSignature {
    ThreeFour,
    FourFour,
    FiveFour,
    SixEight,
    SevenEight,
}

impl TimeSignature {
    /// The length of one bar, in ticks.
    const fn bar_ticks(self) -> u32 {
        let (numerator, denominator) = match self {
            Self::ThreeFour => (3, 4),
            Self::FourFour => (4, 4),
            Self::FiveFour => (5, 4),
            Self::SixEight => (6, 8),
            Self::SevenEight => (7, 8),
        };
        numerator * 4 * TICKS_PER_QUARTER / denominator
    }
}

/// The length of a Pattern in bars, from 1 to 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars(u8);

impl Bars {
    /// `count` bars, or `None` unless `count` is from 1 to 4.
    pub const fn new(count: u8) -> Option<Self> {
        if count >= 1 && count <= 4 {
            Some(Self(count))
        } else {
            None
        }
    }
}

/// How hard a Pad is played, from 1 to 127.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Velocity(u8);

impl Velocity {
    /// The highest velocity, which plays a Pad at its own gain.
    pub const MAX: Self = Self(127);

    /// Velocity `value`, or `None` unless `value` is from 1 to 127.
    pub const fn new(value: u8) -> Option<Self> {
        if value >= 1 && value <= Self::MAX.0 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// What the velocity multiplies the Pad's gain by: (velocity / 127)².
    pub(crate) fn gain(self) -> f32 {
        (f32::from(self.0) / f32::from(Self::MAX.0)).powi(2)
    }
}

/// The Project Tempo: quarter notes per minute, from 40.0 to 250.0 in steps of 0.1, in
/// every Time Signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectTempo {
    /// Tenths of a BPM, so positions are computed in whole numbers.
    tenths: u16,
}

impl ProjectTempo {
    /// The tempo of `tenths` tenths of a BPM, or `None` unless it is from 400 to 2500.
    pub const fn from_tenths(tenths: u16) -> Option<Self> {
        if tenths >= 400 && tenths <= 2_500 {
            Some(Self { tenths })
        } else {
            None
        }
    }

    /// The frame, at `sample_rate`, nearest to `ticks` ticks after playback started;
    /// halves round up. Exact: the only rounding is this one.
    pub(crate) fn frame_at(self, ticks: u64, sample_rate: SampleRate) -> u64 {
        // ticks / 960 × 60 / (tenths / 10) × rate, as one fraction.
        let numerator = ticks * 600 * u64::from(sample_rate.hz());
        let denominator = u64::from(TICKS_PER_QUARTER) * u64::from(self.tenths);
        (numerator + denominator / 2) / denominator
    }
}

/// One triggering of a Pad inside a Pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Where in the Pattern the Pad plays.
    pub tick: Tick,
    pub pad: PadId,
    pub velocity: Velocity,
}

/// Why a [`Pattern`] can't be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    /// Every Hit starts before the Pattern ends.
    #[error("the Hit of Pad {pad} at tick {} is past the Pattern's end", tick.0)]
    HitPastEnd { pad: PadId, tick: Tick },
    /// A Pad has at most one Hit at a tick.
    #[error("Pad {pad} has two Hits at tick {}", tick.0)]
    DuplicateHit { pad: PadId, tick: Tick },
}

/// A loop of 1 to 4 bars holding Hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// The length in ticks.
    length: u32,
    /// In the order they play: by tick, then by Pad.
    hits: Vec<Hit>,
}

impl Pattern {
    /// A Pattern of `bars` bars of `time_signature` with `hits`, in any order. Built
    /// off the audio thread (ADR-0005).
    pub fn new(
        bars: Bars,
        time_signature: TimeSignature,
        mut hits: Vec<Hit>,
    ) -> Result<Self, PatternError> {
        let length = u32::from(bars.0) * time_signature.bar_ticks();
        hits.sort_unstable_by_key(|hit| (hit.tick, hit.pad));
        if let Some(&Hit { pad, tick, .. }) = hits.last()
            && tick.0 >= length
        {
            return Err(PatternError::HitPastEnd { pad, tick });
        }
        if let Some([Hit { pad, tick, .. }, _]) = hits
            .array_windows()
            .find(|[hit, next]| (hit.tick, hit.pad) == (next.tick, next.pad))
        {
            return Err(PatternError::DuplicateHit {
                pad: *pad,
                tick: *tick,
            });
        }
        Ok(Self { length, hits })
    }

    /// The length of one pass, in ticks.
    pub(crate) fn length(&self) -> u32 {
        self.length
    }

    /// The Hits in the order they play.
    pub(crate) fn hits(&self) -> &[Hit] {
        &self.hits
    }
}
