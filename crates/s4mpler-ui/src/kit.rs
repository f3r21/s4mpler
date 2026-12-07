//! The Kit (ADR-0013): the whole look of the app, read from a `kit.json` of format 1
//! (`docs/specs/m7-kits.md`).
//!
//! Every variant of every Kit Part is parsed and kept, but until M7 `s4mpler-ui` paints
//! only Instrument's: flat matte caps, opaque Pads, square lights without glow and the
//! Instrument Display. [`Kit::unpainted_variants`] names the rest.

use std::collections::BTreeMap;

use egui::Color32;
use serde::{Deserialize, Deserializer};

/// The Instrument Kit, the default (`design/kits/instrument/kit.json`).
const INSTRUMENT_JSON: &str = include_str!("../../../design/kits/instrument/kit.json");

/// The only Kit file format this version reads.
const FORMAT: u64 = 1;
/// Longest `id`, `name`, `author` and `licence`, in characters.
const MAX_ID_LEN: usize = 40;
const MAX_TEXT_LEN: usize = 60;

/// Why a Kit file can't be used.
#[derive(Debug, thiserror::Error)]
pub enum KitError {
    /// The file is not valid JSON, or a required key is missing or has the wrong type.
    #[error("the Kit file is not valid: {0}")]
    Invalid(#[from] serde_json::Error),
    /// The file is of a format this version doesn't read.
    #[error("Kit format {0} is not supported; s4mpler reads format 1")]
    UnsupportedFormat(u64),
    /// The `id` is not 1 to 40 characters of `a`–`z`, `0`–`9` and `-`.
    #[error("Kit id `{0}` must be 1 to 40 characters of a-z, 0-9 and -")]
    InvalidId(String),
    /// A text field is longer than 60 characters.
    #[error("Kit {0} is longer than 60 characters")]
    TooLong(&'static str),
}

/// A Kit: five Kit Parts and a 16-colour Pad palette.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kit {
    /// Unique id, also the Kit's folder name.
    pub id: String,
    /// Shown in the Kits window.
    pub name: String,
    /// Shown in the Kits window.
    pub author: String,
    /// Shown when importing.
    #[serde(default)]
    pub licence: Option<String>,
    /// The surface, text and state colours.
    pub colors: KitColors,
    /// The colour of each Pad position, the same in every Bank.
    pub pad_palette: PadPalette,
    /// The window background and panels.
    pub shell: Shell,
    /// Every button and segment.
    pub caps: Caps,
    /// The Pads.
    pub pads: PadSet,
    /// LEDs, sounding Pads and the playhead.
    pub lights: Lights,
    /// The recessed screens and readouts.
    pub display: Display,
}

impl Kit {
    /// Reads a Kit from the text of a `kit.json`.
    ///
    /// # Errors
    ///
    /// [`KitError`] when the text is not a valid Kit of format 1.
    pub fn from_json(json: &str) -> Result<Self, KitError> {
        #[derive(Deserialize)]
        struct Header {
            format: u64,
        }
        let header: Header = serde_json::from_str(json)?;
        if header.format != FORMAT {
            return Err(KitError::UnsupportedFormat(header.format));
        }
        let kit: Self = serde_json::from_str(json)?;
        let id_ok = (1..=MAX_ID_LEN).contains(&kit.id.len())
            && kit
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !id_ok {
            return Err(KitError::InvalidId(kit.id));
        }
        for (field, text) in [
            ("name", Some(&kit.name)),
            ("author", Some(&kit.author)),
            ("licence", kit.licence.as_ref()),
        ] {
            if text.is_some_and(|text| text.chars().count() > MAX_TEXT_LEN) {
                return Err(KitError::TooLong(field));
            }
        }
        Ok(kit)
    }

    /// The bundled Instrument Kit, the default.
    #[must_use]
    pub fn instrument() -> Self {
        Self::from_json(INSTRUMENT_JSON).expect("the bundled Instrument Kit is a valid Kit")
    }

    /// The colour of Pad `position` in `tone`.
    #[must_use]
    pub fn pad_color(&self, position: PadPosition, tone: PadTone) -> Color32 {
        let palette = match tone {
            PadTone::Bright => &self.pad_palette.bright,
            PadTone::Dim => &self.pad_palette.dim,
        };
        palette[position.index()]
    }

    /// The parts of this Kit that `s4mpler-ui` paints as Instrument's until M7, by key.
    #[must_use]
    pub fn unpainted_variants(&self) -> Vec<&'static str> {
        let mut variants = Vec::new();
        if self.shell.texture.is_some() {
            variants.push("shell.texture");
        }
        if self.caps.profile != CapProfile::Flat {
            variants.push("caps.profile");
        }
        if self.caps.material != CapMaterial::MatteRubber {
            variants.push("caps.material");
        }
        if self.caps.travel.depth > 0.0 {
            variants.push("caps.travel");
        }
        if self.caps.texture.is_some() {
            variants.push("caps.texture");
        }
        if self.pads.material != PadMaterial::OpaqueRubber {
            variants.push("pads.material");
        }
        if self.pads.texture.is_some() {
            variants.push("pads.texture");
        }
        if !self.pads.overrides.is_empty() {
            variants.push("pads.overrides");
        }
        if self.lights.shape != LightShape::Square {
            variants.push("lights.shape");
        }
        if self.lights.glow.radius > 0.0 && self.lights.glow.strength > 0.0 {
            variants.push("lights.glow");
        }
        if self.lights.pulse.enabled {
            variants.push("lights.pulse");
        }
        if self.lights.decay_ms > 0 {
            variants.push("lights.decayMs");
        }
        if self.display.style != DisplayStyle::Instrument {
            variants.push("display.style");
        }
        variants
    }
}

/// One of the 16 Pad positions, 1 to 16, the same in every Bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PadPosition(u8);

impl PadPosition {
    /// Pad position `number`, if it is 1 to 16.
    #[must_use]
    pub fn new(number: u8) -> Option<Self> {
        (1..=16).contains(&number).then_some(Self(number))
    }

    /// The position, 1 to 16.
    #[must_use]
    pub fn number(self) -> u8 {
        self.0
    }

    fn index(self) -> usize {
        usize::from(self.0 - 1)
    }
}

/// Which tone of a Pad's colour: bright for the selected Pad and Chop, dim for the others
/// (M1-AC-28).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadTone {
    /// The `pad-NN` tone.
    Bright,
    /// The `pad-NN-dim` tone.
    Dim,
}

/// Every colour token of `design/tokens.json` except `focus` and the Pad colours.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct KitColors {
    #[serde(deserialize_with = "color")]
    pub ground: Color32,
    #[serde(deserialize_with = "color")]
    pub panel: Color32,
    #[serde(deserialize_with = "color")]
    pub raised: Color32,
    #[serde(deserialize_with = "color")]
    pub readout: Color32,
    #[serde(deserialize_with = "color")]
    pub line: Color32,
    #[serde(deserialize_with = "color")]
    pub edge: Color32,
    #[serde(deserialize_with = "color")]
    pub text: Color32,
    #[serde(rename = "text-2", deserialize_with = "color")]
    pub text_2: Color32,
    #[serde(rename = "text-3", deserialize_with = "color")]
    pub text_3: Color32,
    #[serde(rename = "text-4", deserialize_with = "color")]
    pub text_4: Color32,
    #[serde(deserialize_with = "color")]
    pub signal: Color32,
    #[serde(deserialize_with = "color")]
    pub danger: Color32,
    #[serde(deserialize_with = "color")]
    pub wave_idle: Color32,
}

/// The 16 Pad colours in two tones, Pad positions 1 to 16.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PadPalette {
    /// `pad-01` … `pad-16`.
    #[serde(deserialize_with = "palette")]
    pub bright: [Color32; 16],
    /// `pad-01-dim` … `pad-16-dim`.
    #[serde(deserialize_with = "palette")]
    pub dim: [Color32; 16],
}

/// The Shell: window background and panels.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shell {
    /// Drawn over `ground` and `panel` only (from M7).
    pub texture: Option<Texture>,
}

/// The Caps: every button and segment.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Caps {
    /// Face shape.
    pub profile: CapProfile,
    /// How the face is shaded.
    pub material: CapMaterial,
    /// Cap at rest: face.
    #[serde(deserialize_with = "color")]
    pub base: Color32,
    /// Cap at rest: border.
    #[serde(deserialize_with = "color")]
    pub edge: Color32,
    /// Cap at rest: label.
    #[serde(deserialize_with = "color")]
    pub legend: Color32,
    /// Cap that is on: face.
    #[serde(deserialize_with = "color")]
    pub latched: Color32,
    /// Cap that is on: label.
    #[serde(deserialize_with = "color")]
    pub latched_legend: Color32,
    /// Accent caps (Play, Tap Chop, Overdub, Record): face.
    #[serde(deserialize_with = "color")]
    pub accent: Color32,
    /// Accent caps: label.
    #[serde(deserialize_with = "color")]
    pub accent_legend: Color32,
    /// How far a cap moves when pressed.
    pub travel: Travel,
    /// Over cap faces (from M7).
    pub texture: Option<Texture>,
}

/// Cap travel when pressed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Travel {
    /// Depth in points, 0 to 3.
    pub depth: f32,
    /// Duration in milliseconds, 0 to 120.
    pub ms: u32,
}

/// The face shape of the Caps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapProfile {
    Flat,
    Domed,
    Sculpted,
}

/// How the face of the Caps is shaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapMaterial {
    MatteRubber,
    GlossPlastic,
    Metal,
    Translucent,
}

/// The Pad Set: the Pads.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PadSet {
    /// Pad material.
    pub material: PadMaterial,
    /// Pad body.
    #[serde(deserialize_with = "color")]
    pub base: Color32,
    /// Pad border.
    #[serde(deserialize_with = "color")]
    pub edge: Color32,
    /// Over Pad bodies (from M7).
    pub texture: Option<Texture>,
    /// A different cap on chosen Pads, by Pad id (`A1` … `D16`) (from M7).
    pub overrides: BTreeMap<String, PadOverride>,
}

/// The material of the Pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PadMaterial {
    OpaqueRubber,
    TranslucentLit,
}

/// A different cap on one Pad.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PadOverride {
    #[serde(default)]
    pub material: Option<PadMaterial>,
    #[serde(default, deserialize_with = "optional_color")]
    pub base: Option<Color32>,
    #[serde(default)]
    pub texture: Option<Texture>,
}

/// The Lights: LEDs, sounding Pads and the playhead.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lights {
    /// LED shape.
    pub shape: LightShape,
    /// Lit LED.
    #[serde(deserialize_with = "color")]
    pub on: Color32,
    /// Unlit LED.
    #[serde(deserialize_with = "color")]
    pub off: Color32,
    /// The playhead.
    #[serde(deserialize_with = "color")]
    pub playhead: Color32,
    /// Glow around lit lights (from M7).
    pub glow: Glow,
    /// Slow brightness pulse of lit lights (from M7).
    pub pulse: Pulse,
    /// Fade-out after a Pad stops sounding, in milliseconds (from M7).
    pub decay_ms: u32,
}

/// The shape of an LED.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LightShape {
    Square,
    Round,
    Bar,
}

/// Glow around lit lights.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Glow {
    /// Radius in points, 0 to 12.
    pub radius: f32,
    /// Strength, 0 to 1.
    pub strength: f32,
}

/// Slow brightness pulse of lit lights.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pulse {
    /// Whether lit lights pulse.
    pub enabled: bool,
    /// Period in milliseconds, 800 to 4000.
    pub period_ms: u32,
    /// Depth, 0 to 0.5.
    pub depth: f32,
}

/// The Display: Chop Strip, Overview, Zoom and readouts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    /// Display character.
    pub style: DisplayStyle,
    /// Display surface.
    #[serde(deserialize_with = "color")]
    pub background: Color32,
    /// Display border.
    #[serde(deserialize_with = "color")]
    pub edge: Color32,
    /// Values.
    #[serde(deserialize_with = "color")]
    pub ink: Color32,
    /// Secondary values and units.
    #[serde(deserialize_with = "color")]
    pub ink_dim: Color32,
    /// Waveform outside Chops.
    #[serde(deserialize_with = "color")]
    pub wave: Color32,
}

/// The character of the Display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayStyle {
    Instrument,
    LcdAmber,
    OledWhite,
    PhosphorGreen,
}

/// An image or generated pattern laid over a Shell, Caps or a Pad Set (painted from M7).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Texture {
    /// `generated:<name>` or `file:textures/<file>`.
    pub source: String,
    /// Parameters of a generated texture.
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
    /// How the texture fills its surface.
    pub mode: TextureMode,
    /// Scale, 0.25 to 4.
    pub scale: f32,
    /// Opacity, 0 to 1.
    pub opacity: f32,
    /// Tint colour, if any.
    #[serde(deserialize_with = "optional_color")]
    pub tint: Option<Color32>,
}

/// How a Texture fills its surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextureMode {
    /// Repeats at its scale.
    Tile,
    /// Fills the surface, preserving its aspect ratio.
    Cover,
}

/// Parses `#rrggbb`.
fn parse_color(text: &str) -> Option<Color32> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?))
}

fn color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color32, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse_color(&text).ok_or_else(|| {
        serde::de::Error::custom(format!("`{text}` is not a colour of the form #rrggbb"))
    })
}

fn optional_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Color32>, D::Error> {
    #[derive(Deserialize)]
    struct Wrapped(#[serde(deserialize_with = "color")] Color32);
    Ok(Option::<Wrapped>::deserialize(deserializer)?.map(|Wrapped(color)| color))
}

fn palette<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[Color32; 16], D::Error> {
    #[derive(Deserialize)]
    struct Wrapped(#[serde(deserialize_with = "color")] Color32);
    let colors: Vec<Wrapped> = Vec::deserialize(deserializer)?;
    let count = colors.len();
    let colors: Vec<Color32> = colors.into_iter().map(|Wrapped(color)| color).collect();
    colors
        .try_into()
        .map_err(|_| serde::de::Error::custom(format!("a palette has 16 colours, not {count}")))
}
