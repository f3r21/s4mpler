//! Patterns and the Project Tempo, with the ranges and defaults of the M2 spec.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::pad::bounded;
use crate::{OutOfRange, PadId};

/// Ticks in a quarter note.
pub(crate) const TICKS_PER_QUARTER: u32 = 960;

/// A position or length inside a Pattern, in ticks: 960 to a quarter note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ticks(pub u32);

/// The Project Tempo: quarter notes per minute, from 40.0 to 250.0 in steps of 0.1, in
/// every Time Signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProjectTempo {
    /// Tenths of a BPM, so every step is exact.
    tenths: u16,
}

impl ProjectTempo {
    /// The slowest tempo, 40.0 BPM.
    pub const MIN: Self = Self { tenths: 400 };
    /// The fastest tempo, 250.0 BPM.
    pub const MAX: Self = Self { tenths: 2_500 };

    /// The tempo of `tenths` tenths of a BPM, or an error when it is outside
    /// [`Self::MIN`] to [`Self::MAX`].
    pub fn from_tenths(tenths: u16) -> Result<Self, OutOfRange> {
        if (Self::MIN.tenths..=Self::MAX.tenths).contains(&tenths) {
            Ok(Self { tenths })
        } else {
            Err(OutOfRange {
                setting: "Project Tempo",
                value: f64::from(tenths) / 10.0,
                min: f64::from(Self::MIN.tenths) / 10.0,
                max: f64::from(Self::MAX.tenths) / 10.0,
            })
        }
    }

    /// The tempo in tenths of a BPM.
    #[must_use]
    pub fn tenths(self) -> u16 {
        self.tenths
    }
}

impl Default for ProjectTempo {
    fn default() -> Self {
        Self { tenths: 1_200 }
    }
}

/// Saved as tenths of a BPM.
impl Serialize for ProjectTempo {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.tenths.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ProjectTempo {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_tenths(u16::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

/// Identifies a Pattern within its Project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PatternId(pub u32);

bounded!(
    /// The length of a Pattern in bars, 1 to 4.
    Bars(u8, "u8"),
    "bars",
    1,
    4,
    1
);
bounded!(
    /// How hard a Hit plays its Pad, 1 to 127. The default is that of the keyboard.
    Velocity(u8, "u8"),
    "velocity",
    1,
    127,
    100
);
bounded!(
    /// How late Swing plays odd Steps, as a percentage: 50 is straight, 75 delays them
    /// by half a Step.
    SwingAmount(u8, "u8"),
    "swing",
    50,
    75,
    50
);

/// The meter of a Pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeSignature {
    #[serde(rename = "3/4")]
    ThreeFour,
    #[default]
    #[serde(rename = "4/4")]
    FourFour,
    #[serde(rename = "5/4")]
    FiveFour,
    #[serde(rename = "6/8")]
    SixEight,
    #[serde(rename = "7/8")]
    SevenEight,
}

impl TimeSignature {
    /// The beats of one bar and the part of a whole note each lasts.
    fn fraction(self) -> (u32, u32) {
        match self {
            Self::ThreeFour => (3, 4),
            Self::FourFour => (4, 4),
            Self::FiveFour => (5, 4),
            Self::SixEight => (6, 8),
            Self::SevenEight => (7, 8),
        }
    }

    /// The length of one beat of the denominator.
    #[must_use]
    pub fn beat(self) -> Ticks {
        Ticks(4 * TICKS_PER_QUARTER / self.fraction().1)
    }

    /// The length of one bar.
    #[must_use]
    pub fn bar(self) -> Ticks {
        Ticks(self.fraction().0 * self.beat().0)
    }
}

/// As it is written, e.g. `6/8`.
impl fmt::Display for TimeSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (beats, part) = self.fraction();
        write!(f, "{beats}/{part}")
    }
}

/// The length of the Steps that Swing delays every second one of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwingResolution {
    #[serde(rename = "1/8")]
    Eighth,
    #[default]
    #[serde(rename = "1/16")]
    Sixteenth,
}

/// The Swing of a Pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Swing {
    pub amount: SwingAmount,
    pub resolution: SwingResolution,
}

/// One triggering of a Pad inside a Pattern.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Where the Pad plays, from the Pattern's start and before Swing.
    pub tick: Ticks,
    pub pad: PadId,
    pub velocity: Velocity,
    /// How long a Gate Pad is held, 1 to [`crate::MAX_HIT_LENGTH`] ticks; One-shot Pads don't
    /// use it.
    pub length: Ticks,
}

/// A loop of 1 to 4 bars holding Hits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    /// Unique within the Project.
    pub id: PatternId,
    /// Shown to the user; two Patterns may have the same name.
    pub name: String,
    pub bars: Bars,
    pub time_signature: TimeSignature,
    pub swing: Swing,
    /// By tick, then by Pad; a Pad has at most one Hit at a tick, and every Hit starts
    /// before the Pattern ends.
    pub hits: Vec<Hit>,
}

impl Pattern {
    /// A Pattern of 1 bar of 4/4 without Swing or Hits.
    pub(crate) fn new(id: PatternId, name: String) -> Self {
        Self {
            id,
            name,
            bars: Bars::default(),
            time_signature: TimeSignature::default(),
            swing: Swing::default(),
            hits: Vec::new(),
        }
    }

    /// The length of one pass.
    #[must_use]
    pub fn length(&self) -> Ticks {
        Ticks(u32::from(self.bars.get()) * self.time_signature.bar().0)
    }

    /// Where the Hit of `pad` at `tick` is in `hits`, or where it would go.
    pub(crate) fn find_hit(&self, pad: PadId, tick: Ticks) -> Result<usize, usize> {
        self.hits
            .binary_search_by_key(&(tick, pad), |hit| (hit.tick, hit.pad))
    }
}
