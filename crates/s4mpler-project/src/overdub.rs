//! Overdub: the Hit that a Pad press during recording becomes, with Quantize.

use crate::pattern::TICKS_PER_QUARTER;
use crate::{Hit, PadId, Pattern, Ticks, Velocity};

const SIXTEENTH: Ticks = Ticks(TICKS_PER_QUARTER / 4);

/// When something happened in a Pattern, in ticks from the start of a pass. Unlike
/// [`Ticks`] it falls between ticks too, is negative before the pass (in the Count-in),
/// and goes on past the Pattern's end.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct PatternTime(pub f64);

/// The resolution whose Steps recorded Hits move to, or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantize {
    Off,
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
    EighthTriplet,
    SixteenthTriplet,
}

impl Quantize {
    /// The length of a Step, or `None` when Quantize is off.
    #[must_use]
    pub fn step(self) -> Option<Ticks> {
        match self {
            Self::Off => None,
            Self::Quarter => Some(Ticks(TICKS_PER_QUARTER)),
            Self::Eighth => Some(Ticks(TICKS_PER_QUARTER / 2)),
            Self::Sixteenth => Some(SIXTEENTH),
            Self::ThirtySecond => Some(Ticks(TICKS_PER_QUARTER / 8)),
            Self::EighthTriplet => Some(Ticks(TICKS_PER_QUARTER / 3)),
            Self::SixteenthTriplet => Some(Ticks(TICKS_PER_QUARTER / 6)),
        }
    }
}

/// A press of a Pad while Overdub is on, in the time of the pass it was pressed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadPress {
    pub pad: PadId,
    pub pressed: PatternTime,
    /// The length of the pass it was pressed in, or of the first pass for a press in the
    /// Count-in. It differs from the Pattern's when the Pattern's Bars or Time Signature
    /// changed during that pass.
    pub pass_length: Ticks,
    /// When the Pad was released, if it was in Gate mode when pressed: past the end of
    /// that pass if it was held across the loop point. `None` if it was in One-shot mode,
    /// where the release doesn't matter.
    pub released: Option<PatternTime>,
}

impl PadPress {
    /// The Hit this press records into `pattern`, or `None` when it is too early in the
    /// Count-in to be recorded.
    pub(crate) fn to_hit(self, pattern: &Pattern, quantize: Quantize) -> Option<Hit> {
        Some(Hit {
            tick: self.tick(quantize)?,
            pad: self.pad,
            velocity: Velocity::default(),
            length: self.length(pattern.length(), quantize),
        })
    }

    /// The Step nearest to the press, or the nearest tick when Quantize is off. The end
    /// of the pass counts as Step 0 of the next one, also where it cuts a Step short.
    fn tick(self, quantize: Quantize) -> Option<Ticks> {
        let pressed = self.pressed.0;
        if pressed < 0.0 && quantize == Quantize::Off {
            return None;
        }
        let step = f64::from(quantize.step().unwrap_or(Ticks(1)).0);
        let mut nearest = (pressed / step + 0.5).floor() * step;
        let end = f64::from(self.pass_length.0);
        if (end - pressed).abs() <= (nearest - pressed).abs() {
            nearest = 0.0;
        }
        if nearest < 0.0 {
            return None;
        }
        Some(Ticks(nearest as u32))
    }

    /// How long a Gate Pad was held: whole Steps, or whole ticks when Quantize is off, at
    /// least one and at most the Pattern's length. A One-shot Pad, which doesn't use it,
    /// gets one Step, or 1/16 when Quantize is off.
    fn length(self, pattern_length: Ticks, quantize: Quantize) -> Ticks {
        let Some(released) = self.released else {
            return quantize.step().unwrap_or(SIXTEENTH);
        };
        let step = quantize.step().unwrap_or(Ticks(1));
        let held = released.0 - self.pressed.0;
        let steps = (held / f64::from(step.0)).round().max(1.0);
        Ticks((steps * f64::from(step.0)) as u32).min(pattern_length)
    }
}
