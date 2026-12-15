//! Patterns, their Hits and the Project Tempo, as the engine plays them.

use std::ops::Add;

use crate::{PadId, SampleRate};

/// Ticks in a quarter note: the resolution of every position inside a Pattern.
const TICKS_PER_QUARTER: u32 = 960;

/// A position inside a Pattern, in ticks from its start: 960 to a quarter note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick(pub u32);

/// A number of ticks: how long a Hit lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TickCount(pub u32);

/// When something happened in a pass of a Pattern, in ticks from its start: between ticks too,
/// negative before the pass, in the Count-in, and past the Pattern's end.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct PatternTime(pub f64);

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
    /// The beats of one bar and the part of a whole note each lasts.
    const fn fraction(self) -> (u32, u32) {
        match self {
            Self::ThreeFour => (3, 4),
            Self::FourFour => (4, 4),
            Self::FiveFour => (5, 4),
            Self::SixEight => (6, 8),
            Self::SevenEight => (7, 8),
        }
    }

    /// The length of one beat of the denominator, in ticks.
    const fn beat_ticks(self) -> u32 {
        4 * TICKS_PER_QUARTER / self.fraction().1
    }

    /// The length of one bar, in ticks.
    const fn bar_ticks(self) -> u32 {
        self.fraction().0 * self.beat_ticks()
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

/// How late Swing plays odd Steps, as a percentage from 50 to 75.
///
/// 50 is straight; 75 delays them by half a Step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwingAmount(u8);

impl SwingAmount {
    /// The amount that delays nothing.
    const STRAIGHT: Self = Self(50);

    /// Swing of `percent`%, or `None` unless `percent` is from 50 to 75.
    pub const fn new(percent: u8) -> Option<Self> {
        if percent >= 50 && percent <= 75 {
            Some(Self(percent))
        } else {
            None
        }
    }
}

/// The length of the Steps that Swing delays every second one of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingResolution {
    Eighth,
    Sixteenth,
}

impl SwingResolution {
    /// The length of one Step, in ticks.
    const fn step_ticks(self) -> u32 {
        match self {
            Self::Eighth => TICKS_PER_QUARTER / 2,
            Self::Sixteenth => TICKS_PER_QUARTER / 4,
        }
    }
}

/// The Swing of a Pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swing {
    pub amount: SwingAmount,
    pub resolution: SwingResolution,
}

impl Swing {
    /// No delay: how a Pattern plays until it gets another Swing.
    const STRAIGHT: Self = Self {
        amount: SwingAmount::STRAIGHT,
        resolution: SwingResolution::Sixteenth,
    };

    /// How late a Hit at `tick` of a bar plays: (2 × swing − 1) × the Step when it is exactly
    /// on an odd Step, zero otherwise.
    fn delay(self, tick: Tick) -> FineTicks {
        let step = self.resolution.step_ticks();
        if tick.0 % (2 * step) == step {
            // 2 × swing − 1 is twice the percentage over 50%, so this division is exact.
            let percent = 2 * i64::from(self.amount.0 - SwingAmount::STRAIGHT.0);
            FineTicks(percent * FineTicks::of_ticks(step).0 / 100)
        } else {
            FineTicks::ZERO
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

    /// How many ticks of a Pattern pass in a second at this tempo.
    #[must_use]
    pub fn ticks_per_second(self) -> f64 {
        f64::from(TICKS_PER_QUARTER) * f64::from(self.tenths) / 600.0
    }

    /// What one frame lasts, in the units of [`PatternPosition`].
    fn frame_units(self) -> i64 {
        i64::from(TICKS_PER_QUARTER) * i64::from(self.tenths)
    }
}

/// A position or distance in a Pattern in fiftieths of a tick. Swing is a whole percentage,
/// so it delays a Hit by a whole number of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FineTicks(i64);

impl FineTicks {
    pub(crate) const ZERO: Self = Self(0);

    const PER_TICK: i64 = 50;

    fn of_ticks(ticks: u32) -> Self {
        Self(i64::from(ticks) * Self::PER_TICK)
    }
}

impl Add for FineTicks {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

/// An exact position or distance in a Pattern, in units of 1 / (600 × sample rate) of a
/// tick. One frame at `tenths` / 10 BPM lasts 960 × `tenths` of them, a whole number at
/// any Project Tempo, so going on frame by frame never rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PatternPosition(i64);

impl PatternPosition {
    pub(crate) const ZERO: Self = Self(0);

    /// The position of `ticks` at `sample_rate`.
    pub(crate) fn new(ticks: FineTicks, sample_rate: SampleRate) -> Self {
        Self(ticks.0 * (600 / FineTicks::PER_TICK) * i64::from(sample_rate.hz()))
    }

    /// The whole frames from here to `target` at `tempo`, rounded to the nearest, halves
    /// up; zero when `target` is already past.
    pub(crate) fn frames_until(self, target: Self, tempo: ProjectTempo) -> u64 {
        let frame = tempo.frame_units();
        let frames = (2 * (target.0 - self.0) + frame).div_euclid(2 * frame);
        u64::try_from(frames).unwrap_or(0)
    }

    /// Goes on by `frames` frames at `tempo`.
    pub(crate) fn advance(&mut self, frames: usize, tempo: ProjectTempo) {
        self.0 += frames as i64 * tempo.frame_units();
    }

    /// The position one frame before this one at `tempo`.
    pub(crate) fn previous_frame(self, tempo: ProjectTempo) -> Self {
        Self(self.0 - tempo.frame_units())
    }

    /// The position in ticks at `sample_rate`.
    pub(crate) fn time(self, sample_rate: SampleRate) -> PatternTime {
        PatternTime(self.0 as f64 / (600.0 * f64::from(sample_rate.hz())))
    }

    /// The same position counted from `start`; negative when it is before `start`.
    pub(crate) fn since(self, start: Self) -> Self {
        Self(self.0 - start.0)
    }
}

impl Add for PatternPosition {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

/// One triggering of a Pad inside a Pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Where in the Pattern the Pad plays, before Swing.
    pub tick: Tick,
    pub pad: PadId,
    pub velocity: Velocity,
    /// How long a Gate Pad is held, also past the Pattern's end. One-shot Pads don't use
    /// it.
    pub length: TickCount,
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
    /// The length of one bar, in ticks.
    bar: u32,
    /// The length of one beat of the Time Signature's denominator, in ticks.
    beat: u32,
    swing: Swing,
    /// In the order they play: by when they start, with Swing, then by Pad.
    hits: Vec<Hit>,
}

impl Pattern {
    /// A Pattern of `bars` bars of `time_signature` with `hits`, in any order, and without
    /// Swing. Built off the audio thread (ADR-0005).
    pub fn new(
        bars: Bars,
        time_signature: TimeSignature,
        mut hits: Vec<Hit>,
    ) -> Result<Self, PatternError> {
        let bar = time_signature.bar_ticks();
        let length = u32::from(bars.0) * bar;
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
        Ok(Self {
            length,
            bar,
            beat: time_signature.beat_ticks(),
            swing: Swing::STRAIGHT,
            hits,
        })
    }

    /// The same Pattern played with `swing`. Its Hits keep their ticks.
    #[must_use]
    pub fn with_swing(mut self, swing: Swing) -> Self {
        self.swing = swing;
        // A late Hit can start after Hits at later ticks.
        let mut hits = std::mem::take(&mut self.hits);
        hits.sort_unstable_by_key(|hit| (self.start_of(hit), hit.pad, hit.tick));
        self.hits = hits;
        self
    }

    /// The length of one pass.
    pub(crate) fn length(&self) -> FineTicks {
        FineTicks::of_ticks(self.length)
    }

    /// The length of one pass, in whole ticks.
    pub(crate) fn length_in_ticks(&self) -> TickCount {
        TickCount(self.length)
    }

    /// The length of one beat of the Time Signature's denominator.
    pub(crate) fn beat(&self) -> FineTicks {
        FineTicks::of_ticks(self.beat)
    }

    /// Where a Count-in starts: one bar before the Pattern.
    pub(crate) fn count_in_start(&self) -> FineTicks {
        FineTicks(-FineTicks::of_ticks(self.bar).0)
    }

    /// The beat of the Count-in before the one at `next`, counted from 1.
    pub(crate) fn count_in_beat_before(&self, next: FineTicks) -> u8 {
        // At most the 7 beats of a bar of 7/8.
        ((next.0 - self.count_in_start().0) / self.beat().0) as u8
    }

    /// Whether a bar starts at `position`.
    pub(crate) fn is_bar_start(&self, position: FineTicks) -> bool {
        position.0 % FineTicks::of_ticks(self.bar).0 == 0
    }

    /// When `hit` starts, with Swing, from the start of the pass it plays in.
    pub(crate) fn start_of(&self, hit: &Hit) -> FineTicks {
        // From the start of the bar, so beat 1 is never late, also in 7/8 at 1/8.
        let in_bar = Tick(hit.tick.0 % self.bar);
        FineTicks::of_ticks(hit.tick.0) + self.swing.delay(in_bar)
    }

    /// Where `hit` plays, with this Pattern's Swing, in ticks from the start of the pass:
    /// between two ticks when Swing delays it by part of one. Playback starts it there too.
    #[must_use]
    pub fn swung_position(&self, hit: &Hit) -> PatternTime {
        PatternTime(self.start_of(hit).0 as f64 / FineTicks::PER_TICK as f64)
    }

    /// When `hit` ends, its length after it starts, from the start of the pass it plays in.
    pub(crate) fn end_of(&self, hit: &Hit) -> FineTicks {
        self.start_of(hit) + FineTicks::of_ticks(hit.length.0)
    }

    /// The Hits in the order they play.
    pub(crate) fn hits(&self) -> &[Hit] {
        &self.hits
    }
}
