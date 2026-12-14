//! Pads, their Banks and their Pad Settings, as the engine plays them.

use std::fmt;
use std::ops::{Index, IndexMut};
use std::time::Duration;

use crate::StereoBuffer;

/// Pads per Bank.
pub const PADS_PER_BANK: usize = 16;
/// Pads of every Bank together.
pub const PAD_COUNT: usize = 4 * PADS_PER_BANK;

/// A group of 16 Pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bank {
    A,
    B,
    C,
    D,
}

impl Bank {
    /// Every Bank, from A to D.
    pub const ALL: [Bank; 4] = [Bank::A, Bank::B, Bank::C, Bank::D];
}

/// One of the 64 Pads: a Bank and a number from 1 to 16, Pad 1 at the top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PadId(u8);

impl PadId {
    /// Pad `number` of `bank`, or `None` unless `number` is from 1 to 16.
    pub const fn new(bank: Bank, number: u8) -> Option<Self> {
        if number == 0 || number as usize > PADS_PER_BANK {
            return None;
        }
        Some(Self(bank as u8 * PADS_PER_BANK as u8 + number - 1))
    }

    /// Every Pad: Bank A first, each Bank from Pad 1 to Pad 16.
    pub fn all() -> impl Iterator<Item = PadId> {
        (0..PAD_COUNT as u8).map(Self)
    }

    /// The Bank the Pad belongs to.
    pub const fn bank(self) -> Bank {
        Bank::ALL[self.0 as usize / PADS_PER_BANK]
    }

    /// The Pad's number in its Bank, from 1 to 16.
    pub const fn number(self) -> u8 {
        self.0 % PADS_PER_BANK as u8 + 1
    }

    /// The Pad's place among all 64, from 0.
    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }

    /// The Pad whose [`PadId::index`] is `index`.
    pub(crate) const fn from_index(index: usize) -> Self {
        Self(index as u8)
    }
}

impl fmt::Display for PadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}{}", self.bank(), self.number())
    }
}

/// Whether a Pad plays its whole Chop once pressed or only while held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerMode {
    /// Plays the whole Chop; releasing the Pad has no effect.
    #[default]
    OneShot,
    /// Plays while held; releasing the Pad starts the release stage.
    Gate,
}

/// Whether pressing a sounding Pad restarts it or layers a new Voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceMode {
    /// A press fades the Pad's sounding Voices out and starts a new one.
    #[default]
    Mono,
    /// Each press adds a Voice.
    Poly,
}

/// A numbered Choke Group, 1 to 8. A Pad in none has no `ChokeGroup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChokeGroup(u8);

impl ChokeGroup {
    /// Choke Group `number`, or `None` unless `number` is from 1 to 8.
    pub const fn new(number: u8) -> Option<Self> {
        if number >= 1 && number <= 8 {
            Some(Self(number))
        } else {
            None
        }
    }

    /// The group's number, from 1 to 8.
    pub const fn number(self) -> u8 {
        self.0
    }
}

/// Which band a Pad's filter keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterType {
    /// No filter.
    #[default]
    Off,
    LowPass,
    HighPass,
}

/// The 12 dB/oct filter each Voice of a Pad plays through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub filter_type: FilterType,
    /// Cutoff in Hz, 20 to 20 000.
    pub cutoff: f32,
    /// Resonance in percent, 0 to 100: from Q 0.707 (Butterworth) up to Q 10.
    pub resonance: f32,
}

impl Default for Filter {
    /// Off, at 20 kHz and no resonance.
    fn default() -> Self {
        Self {
            filter_type: FilterType::Off,
            cutoff: 20_000.0,
            resonance: 0.0,
        }
    }
}

/// The sound controls of one Pad that the engine plays so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadSettings {
    /// Level in dB, from −∞ (`f32::NEG_INFINITY`, silent) to +6.
    pub volume: f32,
    /// Balance from L100 (−100) through centre (0) to R100 (100). The centre plays
    /// both channels at full level; panning turns the opposite channel down linearly,
    /// to silence at 100.
    pub pan: i8,
    /// Tune in semitones, −24 to +24.
    pub semitones: i8,
    /// Fine tune in cents, −100 to +100.
    pub cents: i8,
    /// How long a Voice takes to rise linearly from silence to full level, 0 to 2 s;
    /// zero starts it at full level.
    pub attack: Duration,
    pub trigger_mode: TriggerMode,
    pub voice_mode: VoiceMode,
    /// Starting this Pad fades out the Voices of the other Pads in the same group.
    pub choke_group: Option<ChokeGroup>,
    /// How long a released Gate Voice takes to fall linearly from its level to
    /// silence; zero stops it at once.
    pub release: Duration,
    pub filter: Filter,
    /// Plays the Chop from its end to its start.
    pub reverse: bool,
    /// Repeats the Chop, crossing its end into its start over 10 ms, until a Gate Pad
    /// is released or the Voice is stopped.
    pub looping: bool,
}

/// One Pad: at most one Chop, as audio at the engine rate, and its Pad Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub chop: Option<StereoBuffer>,
    pub settings: PadSettings,
}

/// The 64 Pads of the four Banks, indexed by [`PadId`].
#[derive(Clone, Debug, PartialEq)]
pub struct Pads(Box<[Pad]>);

impl Pads {
    /// 64 Pads without Chops, each with default Pad Settings.
    pub fn new() -> Self {
        Self(vec![Pad::default(); PAD_COUNT].into_boxed_slice())
    }

    /// Each Pad and its id, in the order of [`PadId::all`].
    pub fn iter(&self) -> impl Iterator<Item = (PadId, &Pad)> {
        PadId::all().zip(self.0.iter())
    }
}

impl Default for Pads {
    fn default() -> Self {
        Self::new()
    }
}

impl Index<PadId> for Pads {
    type Output = Pad;

    fn index(&self, pad: PadId) -> &Pad {
        &self.0[pad.index()]
    }
}

impl IndexMut<PadId> for Pads {
    fn index_mut(&mut self, pad: PadId) -> &mut Pad {
        &mut self.0[pad.index()]
    }
}
