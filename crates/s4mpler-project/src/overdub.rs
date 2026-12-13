//! Overdub: the Hit that a Pad press during recording becomes, with Quantize.

use crate::{Hit, PadId, Pattern, Ticks, Velocity};

/// When something happened in a Pattern, in ticks from the start of a pass. Unlike
/// [`Ticks`] it falls between ticks too, is negative before the pass (in the Count-in),
/// and goes on past the Pattern's end.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct PatternTime(pub f64);

/// The Step that recorded Hits move to, or none.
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
    fn step(self) -> Option<Ticks> {
        match self {
            Self::Off => None,
            Self::Quarter => Some(Ticks(960)),
            Self::Eighth => Some(Ticks(480)),
            Self::Sixteenth => Some(Ticks(240)),
            Self::ThirtySecond => Some(Ticks(120)),
            Self::EighthTriplet => Some(Ticks(320)),
            Self::SixteenthTriplet => Some(Ticks(160)),
        }
    }
}

/// A press of a Pad while Overdub is on, in the time of the pass it was pressed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadPress {
    pub pad: PadId,
    pub pressed: PatternTime,
    /// When a Gate Pad was released, past the Pattern's end if it was held across the
    /// loop point; `None` for a One-shot Pad, which plays on whenever it is released.
    pub released: Option<PatternTime>,
}

impl PadPress {
    /// The Hit this press records into `pattern`, or `None` when it is too early in the
    /// Count-in to be recorded.
    pub(crate) fn to_hit(self, pattern: &Pattern, quantize: Quantize) -> Option<Hit> {
        Some(Hit {
            tick: self.tick(pattern.length(), quantize)?,
            pad: self.pad,
            velocity: Velocity::default(),
            length: self.length(pattern.length(), quantize),
        })
    }

    /// The Step nearest to the press, or the nearest tick when Quantize is off. The end
    /// of the Pattern counts as Step 0 of the next pass, also where it cuts a Step short.
    fn tick(self, pattern_length: Ticks, quantize: Quantize) -> Option<Ticks> {
        let pressed = self.pressed.0;
        if pressed < 0.0 && quantize == Quantize::Off {
            return None;
        }
        let step = f64::from(quantize.step().unwrap_or(Ticks(1)).0);
        let mut nearest = (pressed / step + 0.5).floor() * step;
        let end = f64::from(pattern_length.0);
        if (end - pressed).abs() <= (nearest - pressed).abs() {
            nearest = 0.0;
        }
        if nearest < 0.0 {
            return None;
        }
        Some(Ticks(nearest as u32))
    }

    /// How long a Gate Pad was held: whole Steps, or whole ticks when Quantize is off, at
    /// least one and at most a pass. A One-shot Pad, which doesn't use it, gets one Step,
    /// or 1/16 when Quantize is off.
    fn length(self, pattern_length: Ticks, quantize: Quantize) -> Ticks {
        let Some(released) = self.released else {
            return quantize.step().unwrap_or(Ticks(240));
        };
        let step = quantize.step().unwrap_or(Ticks(1));
        let held = released.0 - self.pressed.0;
        let steps = (held / f64::from(step.0)).round().max(1.0);
        Ticks((steps * f64::from(step.0)) as u32).min(pattern_length)
    }
}
