//! The units a Readout shows a value in, with the content rules of `design/README.md`:
//! `dB`, `st`, `ct`, `ms` under 1 s then `s`, `Hz` under 1 kHz then `kHz`, `%`, pan as
//! `L40` / `C` / `R25`, and the minus sign `−` (U+2212).

/// The minus sign of every negative number shown.
const MINUS: char = '\u{2212}';

/// What a value measures, which says how it is written and read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Level in decibels; −∞ is silence.
    Decibels,
    /// Balance from −100 (L100) through 0 (C) to 100 (R100).
    Pan,
    /// Semitones, signed.
    Semitones,
    /// Cents, signed.
    Cents,
    /// A time in seconds, shown in `ms` under 1 s.
    Seconds,
    /// A frequency in Hz, shown in `kHz` from 1 kHz.
    Hertz,
    /// Percent.
    Percent,
    /// A tempo in BPM, always with one decimal.
    Bpm,
}

impl Unit {
    /// `value` with its unit, as a Readout shows it: `−3 dB`, `L10`, `+15 ct`, `180 ms`,
    /// `3.5 kHz`, `20 %`, `120.0 BPM`.
    #[must_use]
    pub fn format(self, value: f32) -> String {
        match self {
            Self::Decibels if value == f32::NEG_INFINITY => format!("{MINUS}∞ dB"),
            Self::Decibels => format!("{} dB", number(value, 1)),
            Self::Pan => {
                let amount = value.abs().round();
                if amount == 0.0 {
                    "C".to_owned()
                } else if value < 0.0 {
                    format!("L{amount:.0}")
                } else {
                    format!("R{amount:.0}")
                }
            }
            Self::Semitones => format!("{} st", signed(value)),
            Self::Cents => format!("{} ct", signed(value)),
            Self::Seconds if value < 1.0 => format!("{} ms", number(value * 1000.0, 0)),
            Self::Seconds => format!("{} s", number(value, 2)),
            Self::Hertz if value < 1000.0 => format!("{} Hz", number(value, 0)),
            Self::Hertz => format!("{} kHz", number(value / 1000.0, 2)),
            Self::Percent => format!("{} %", number(value, 0)),
            Self::Bpm => format!("{value:.1} BPM"),
        }
    }

    /// The value as it is typed back: the number alone where the unit is always the
    /// same (`−3`, `L10`, `20`), with its unit where [`Unit::format`] changes it
    /// (`180 ms`, `1.25 s`, `3.5k`).
    #[must_use]
    pub fn bare(self, value: f32) -> String {
        let formatted = self.format(value);
        match self {
            Self::Pan | Self::Seconds => formatted,
            Self::Hertz if value >= 1000.0 => formatted.replace(" kHz", "k"),
            _ => formatted
                .split(' ')
                .next()
                .unwrap_or_default()
                .trim_start_matches('+')
                .to_owned(),
        }
    }

    /// The value typed as `text`, with or without a unit: `−3`, `-3 dB`, `-inf`, `L40`,
    /// `C`, `R25`, `+2 st`, `180 ms`, `0.2 s`, `3.5k`, `3500 Hz`, `20 %`, `93.7 BPM`. A time without
    /// a unit is in milliseconds, a frequency without one in Hz. `None` when `text` is
    /// not a value of this unit.
    #[must_use]
    pub fn parse(self, text: &str) -> Option<f32> {
        let text = text.trim().replace(MINUS, "-").to_lowercase();
        let text = text.as_str();
        match self {
            Self::Decibels => {
                let text = text.strip_suffix("db").unwrap_or(text).trim();
                if matches!(text, "-inf" | "-∞" | "-infinity") {
                    return Some(f32::NEG_INFINITY);
                }
                plain(text)
            }
            Self::Pan => {
                if text == "c" {
                    return Some(0.0);
                }
                if let Some(left) = text.strip_prefix('l') {
                    return plain(left.trim()).map(|amount| -amount);
                }
                if let Some(right) = text.strip_prefix('r') {
                    return plain(right.trim());
                }
                plain(text)
            }
            Self::Semitones => plain(text.strip_suffix("st").unwrap_or(text).trim()),
            Self::Cents => plain(text.strip_suffix("ct").unwrap_or(text).trim()),
            Self::Seconds => {
                if let Some(ms) = text.strip_suffix("ms") {
                    return plain(ms.trim()).map(|ms| ms / 1000.0);
                }
                if let Some(seconds) = text.strip_suffix('s') {
                    return plain(seconds.trim());
                }
                plain(text).map(|ms| ms / 1000.0)
            }
            Self::Hertz => {
                let text = text.strip_suffix("hz").unwrap_or(text).trim();
                if let Some(khz) = text.strip_suffix('k') {
                    return plain(khz.trim()).map(|khz| khz * 1000.0);
                }
                plain(text)
            }
            Self::Percent => plain(text.strip_suffix('%').unwrap_or(text).trim()),
            Self::Bpm => plain(text.strip_suffix("bpm").unwrap_or(text).trim()),
        }
    }
}

/// A finite number, with an optional leading sign.
fn plain(text: &str) -> Option<f32> {
    let text = text.strip_prefix('+').unwrap_or(text);
    text.parse::<f32>().ok().filter(|value| value.is_finite())
}

/// `value` with at most `decimals` decimals, trailing zeros dropped, and `−` for
/// negatives.
fn number(value: f32, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    match text.strip_prefix('-') {
        Some("0") => "0".to_owned(),
        Some(magnitude) => format!("{MINUS}{magnitude}"),
        None => text.to_owned(),
    }
}

/// A whole number with its sign, `+` for positives: `−2`, `0`, `+15`.
fn signed(value: f32) -> String {
    let rounded = value.round();
    if rounded > 0.0 {
        format!("+{rounded:.0}")
    } else {
        number(rounded, 0)
    }
}
