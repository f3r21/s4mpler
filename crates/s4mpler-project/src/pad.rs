//! Banks, Pads and Pad Settings, with the ranges and defaults of the M1 spec.

use serde::{Deserialize, Serialize};

use crate::Chop;

/// One of the four Banks of a Project, A to D.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bank {
    A,
    B,
    C,
    D,
}

impl Bank {
    /// The four Banks in order.
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];

    fn index(self) -> usize {
        self as usize
    }
}

/// Number of Pads in a Bank.
pub const PADS_PER_BANK: u8 = 16;

/// The position of one of the 64 Pads: a Bank and a Pad number from 1 to 16. Saved as
/// its name, `A1` to `D16`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PadId {
    bank: Bank,
    number: u8,
}

impl PadId {
    /// Pad `number` (1 to 16, top left to bottom right) of `bank`, or `None` when
    /// `number` is outside 1 to 16.
    #[must_use]
    pub fn new(bank: Bank, number: u8) -> Option<Self> {
        (1..=PADS_PER_BANK)
            .contains(&number)
            .then_some(Self { bank, number })
    }

    /// The Bank of this Pad.
    #[must_use]
    pub fn bank(self) -> Bank {
        self.bank
    }

    /// The Pad number within its Bank, 1 to 16.
    #[must_use]
    pub fn number(self) -> u8 {
        self.number
    }

    /// Every Pad of the Project, Bank A Pad 1 first.
    pub fn all() -> impl Iterator<Item = Self> {
        Bank::ALL
            .into_iter()
            .flat_map(|bank| (1..=PADS_PER_BANK).map(move |number| Self { bank, number }))
    }

    /// Position of this Pad in [`PadId::all`].
    pub(crate) fn index(self) -> usize {
        self.bank.index() * usize::from(PADS_PER_BANK) + usize::from(self.number - 1)
    }
}

/// A text that is not the name of a Pad.
#[derive(Debug, thiserror::Error)]
#[error("{0:?} is not a Pad, A1 to D16")]
pub struct UnknownPad(String);

impl TryFrom<String> for PadId {
    type Error = UnknownPad;

    fn try_from(name: String) -> Result<Self, UnknownPad> {
        let bank = match name.get(..1) {
            Some("A") => Bank::A,
            Some("B") => Bank::B,
            Some("C") => Bank::C,
            Some("D") => Bank::D,
            _ => return Err(UnknownPad(name)),
        };
        let number = name[1..].parse().ok();
        number
            .and_then(|number| Self::new(bank, number))
            .ok_or(UnknownPad(name))
    }
}

impl From<PadId> for String {
    fn from(pad: PadId) -> Self {
        format!("{:?}{}", pad.bank, pad.number)
    }
}

/// One Pad: at most one Chop and its Pad Settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// The Chop this Pad plays, if any.
    pub chop: Option<Chop>,
    /// How this Pad plays its Chop.
    pub settings: PadSettings,
}

/// A value outside its range.
#[derive(Debug, thiserror::Error)]
#[error("{setting} {value} is outside {min} to {max}")]
pub struct OutOfRange {
    pub(crate) setting: &'static str,
    pub(crate) value: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
}

/// Defines a newtype that holds only values in `min..=max`.
macro_rules! bounded {
    ($(#[$doc:meta])* $name:ident($repr:ty, $repr_name:literal), $setting:literal, $min:expr, $max:expr, $default:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(try_from = $repr_name, into = $repr_name)]
        pub struct $name($repr);

        impl $name {
            /// The lowest value.
            pub const MIN: Self = Self($min);
            /// The highest value.
            pub const MAX: Self = Self($max);

            /// `value`, or an error when it is outside [`Self::MIN`] to [`Self::MAX`].
            pub fn new(value: $repr) -> Result<Self, OutOfRange> {
                if ($min..=$max).contains(&value) {
                    Ok(Self(value))
                } else {
                    Err(OutOfRange {
                        setting: $setting,
                        value: f64::from(value),
                        min: f64::from($min),
                        max: f64::from($max),
                    })
                }
            }

            /// The value.
            #[must_use]
            pub fn get(self) -> $repr {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self($default)
            }
        }

        impl TryFrom<$repr> for $name {
            type Error = OutOfRange;

            fn try_from(value: $repr) -> Result<Self, OutOfRange> {
                Self::new(value)
            }
        }

        impl From<$name> for $repr {
            fn from(value: $name) -> $repr {
                value.0
            }
        }
    };
}

pub(crate) use bounded;

bounded!(
    /// Pan from L100 (−100) through centre (0) to R100 (100).
    Pan(i8, "i8"),
    "pan",
    -100,
    100,
    0
);
bounded!(
    /// Tune in semitones, −24 to +24.
    Semitones(i8, "i8"),
    "semitones",
    -24,
    24,
    0
);
bounded!(
    /// Fine tune in cents, −100 to +100.
    Cents(i8, "i8"),
    "cents",
    -100,
    100,
    0
);
bounded!(
    /// Attack time in seconds, 0 to 2.
    Attack(f32, "f32"),
    "attack",
    0.0,
    2.0,
    0.0
);
bounded!(
    /// Release time in seconds, 0 to 5.
    Release(f32, "f32"),
    "release",
    0.0,
    5.0,
    0.0
);
bounded!(
    /// Filter cutoff in Hz, 20 to 20 000.
    Cutoff(f32, "f32"),
    "cutoff",
    20.0,
    20_000.0,
    20_000.0
);
bounded!(
    /// Filter resonance in percent, 0 to 100.
    Resonance(f32, "f32"),
    "resonance",
    0.0,
    100.0,
    0.0
);
bounded!(
    /// Choke Group 1 to 8, or 0 for none.
    ChokeGroup(u8, "u8"),
    "choke group",
    0,
    8,
    0
);

/// Volume in dB, from −∞ (silent) to +6. Saved as `null` for −∞, which JSON can't hold.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "Option<f32>", into = "Option<f32>")]
pub struct Volume(f32);

impl Volume {
    /// Silence.
    pub const SILENT: Self = Self(f32::NEG_INFINITY);
    /// The loudest volume, +6 dB.
    pub const MAX: Self = Self(6.0);

    /// `decibels`, or an error when it is NaN or above +6 dB.
    pub fn new(decibels: f32) -> Result<Self, OutOfRange> {
        if (f32::NEG_INFINITY..=6.0).contains(&decibels) {
            Ok(Self(decibels))
        } else {
            Err(OutOfRange {
                setting: "volume",
                value: f64::from(decibels),
                min: f64::NEG_INFINITY,
                max: 6.0,
            })
        }
    }

    /// The volume in dB; `f32::NEG_INFINITY` when silent.
    #[must_use]
    pub fn decibels(self) -> f32 {
        self.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self(0.0)
    }
}

impl TryFrom<Option<f32>> for Volume {
    type Error = OutOfRange;

    fn try_from(decibels: Option<f32>) -> Result<Self, OutOfRange> {
        decibels.map_or(Ok(Self::SILENT), Self::new)
    }
}

impl From<Volume> for Option<f32> {
    fn from(volume: Volume) -> Self {
        (volume.0 != f32::NEG_INFINITY).then_some(volume.0)
    }
}

/// The filter type of a Pad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterType {
    #[default]
    Off,
    LowPass,
    HighPass,
}

/// The per-Voice filter of a Pad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    #[serde(rename = "type")]
    pub filter_type: FilterType,
    pub cutoff: Cutoff,
    pub resonance: Resonance,
}

/// Whether a Pad plays its whole Chop once pressed or only while held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    OneShot,
    Gate,
}

/// Whether pressing a sounding Pad restarts it or layers a new Voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    #[default]
    Mono,
    Poly,
}

/// The sound controls of one Pad. Sync to BPM arrives in M5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PadSettings {
    pub volume: Volume,
    pub pan: Pan,
    pub semitones: Semitones,
    pub cents: Cents,
    pub attack: Attack,
    pub release: Release,
    pub filter: Filter,
    pub reverse: bool,
    #[serde(rename = "loop")]
    pub looping: bool,
    pub trigger_mode: TriggerMode,
    pub voice_mode: VoiceMode,
    pub choke_group: ChokeGroup,
}
