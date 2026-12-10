//! Sizes, spacing, radii and type styles from `design/tokens.json`, plus the few
//! component metrics that only a guideline in `design/components/` states.
//!
//! Colours never come from here: they come from the active Kit (ADR-0013).

use std::sync::LazyLock;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};
use serde::Deserialize;

const TOKENS_JSON: &str = include_str!("../../../design/tokens.json");

/// The parsed design tokens; the file is bundled, so it parses once.
static TOKENS: LazyLock<Tokens> = LazyLock::new(|| Tokens::parse(TOKENS_JSON));

/// The design tokens of `design/tokens.json`.
#[must_use]
pub fn tokens() -> &'static Tokens {
    &TOKENS
}

/// Height of the bar in the Pad colour on a Pad (`design/components/Pad.md`).
pub const PAD_BAR_HEIGHT: f32 = 3.0;
/// Height of the large Pad of the Play View (`design/components/Pad.md`).
pub const PAD_H_LARGE: f32 = 118.0;
/// Height of the waveform well on a large Pad (`design/components/Pad.md`).
pub const PAD_WAVEFORM_HEIGHT: f32 = 40.0;
/// Dash of a Pad's dashed drop-target border (`design/components/Pad.md`).
pub const PAD_DROP_DASH: f32 = 4.0;
/// Gap of a Pad's dashed drop-target border.
pub const PAD_DROP_GAP: f32 = 3.0;
/// Width and height of a glyph on a Button (`design/README.md`, Iconography: 10–14 px).
pub const BUTTON_GLYPH: f32 = 10.0;
/// Width of a Fader's label column (`design/components/Fader.md`).
pub const FADER_LABEL_WIDTH: f32 = 72.0;
/// Height of a Fader's thumb; its width is the `fader-thumb` token
/// (`design/components/Fader.md`).
pub const FADER_THUMB_HEIGHT: f32 = 14.0;
/// Width of the Readout at the end of a Fader (`design/components/Fader.md`).
pub const FADER_READOUT_WIDTH: f32 = 96.0;
/// Height of the centre tick of a bipolar Fader: the thumb's.
pub const FADER_TICK_HEIGHT: f32 = FADER_THUMB_HEIGHT / 2.0;
/// Width and height of the triangle on a Select field (`design/components/Select.md`).
pub const SELECT_GLYPH: f32 = 8.0;
/// Width of the Sources list on the left of the Chop View
/// (`design/screens/m1/chop-view.png`).
pub const SOURCE_LIST_WIDTH: f32 = 280.0;
/// Height of the Overview (`design/screens/m1/chop-view.png`).
pub const OVERVIEW_HEIGHT: f32 = 60.0;
/// Height of one Chop marker of the Overview (`design/components/Overview.md`).
pub const OVERVIEW_MARKER_HEIGHT: f32 = 3.0;
/// Height of the Zoom's well (`design/screens/m1/chop-view.png`).
pub const ZOOM_HEIGHT: f32 = 250.0;
/// The least height of the Zoom's ruler and well together, however little room a view
/// leaves it: the Zoom is the Chop View's main editing surface.
pub const ZOOM_MIN_HEIGHT: f32 = 160.0;
/// Width of a Chop edge's grab tab in the Zoom (`design/components/Zoom.md`).
pub const ZOOM_TAB_WIDTH: f32 = 14.0;
/// Height of a Chop edge's grab tab in the Zoom (`design/components/Zoom.md`).
pub const ZOOM_TAB_HEIGHT: f32 = 18.0;
/// How strongly the selected Chop's range is tinted with its Pad colour in the Zoom
/// (`design/components/Zoom.md`).
pub const ZOOM_TINT: f32 = 0.10;
/// How strongly a selected range is tinted with `text` in the Overview and the Zoom
/// (`design/components/Overview.md`, `Zoom.md`).
pub const SELECTION_TINT: f32 = 0.10;
/// The least room between two times of the Zoom's ruler.
pub const ZOOM_RULER_SPACING: f32 = 80.0;
/// How far either side of the middle of a narrow Zoom frame in the Overview a drag
/// still takes the frame, so a frame a few points wide can be grabbed.
pub const ZOOM_FRAME_GRAB: f32 = 4.0;
/// Height of a Chop Strip entry (`design/components/ChopStrip.md`): short, so the Zoom
/// keeps [`ZOOM_MIN_HEIGHT`] in the Chop View.
pub const CHOP_STRIP_HEIGHT: f32 = 56.0;
/// Widest a Chop Strip entry gets (`design/components/ChopStrip.md`).
pub const CHOP_STRIP_ENTRY_MAX_WIDTH: f32 = 200.0;

/// Every size, space and type style the widgets read.
#[derive(Clone, Debug)]
pub struct Tokens {
    /// `space-1` … `space-8`.
    pub space: Spacing,
    /// `radius-0` and `radius-1`.
    pub radius: Radius,
    /// The fixed sizes of the `size` group.
    pub size: Sizes,
    /// The type styles.
    pub text: TypeStyles,
}

/// The 4 px spacing grid.
#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    /// Inside readouts; between a label and its control.
    pub s1: f32,
    /// Between controls in a row; Pad padding.
    pub s2: f32,
    /// Between rows of controls.
    pub s3: f32,
    /// Panel padding; between panels.
    pub s4: f32,
    /// Between major regions of a view.
    pub s6: f32,
    /// Outer margin of dialogs.
    pub s8: f32,
}

/// Corner radii.
#[derive(Clone, Copy, Debug)]
pub struct Radius {
    /// LEDs and waveform readouts that touch a panel edge.
    pub r0: f32,
    /// Every control, Pad, readout and panel.
    pub r1: f32,
}

/// Fixed sizes.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// Buttons, segments and readouts.
    pub control_h: f32,
    /// Compact toolbars.
    pub control_h_sm: f32,
    /// Compact Pad (Chop View).
    pub pad_h: f32,
    /// Square LED.
    pub led: f32,
    /// Fader track thickness.
    pub fader_track: f32,
    /// Fader thumb width.
    pub fader_thumb: f32,
    /// Every line and border.
    pub stroke: f32,
    /// Chop boundaries in the Zoom, focus ring, selected Pad.
    pub stroke_strong: f32,
}

/// The type styles of `design/tokens.json`.
#[derive(Clone, Copy, Debug)]
pub struct TypeStyles {
    /// Section and control labels, in capitals.
    pub label: TypeStyle,
    /// Wordmark and view tabs, in capitals.
    pub label_strong: TypeStyle,
    /// Names, messages and tooltips.
    pub body: TypeStyle,
    /// Panel titles and the selected item.
    pub body_strong: TypeStyle,
    /// Window and dialog titles.
    pub title: TypeStyle,
    /// Every number with its unit.
    pub value: TypeStyle,
    /// Transport time and Selected Chop figures.
    pub value_lg: TypeStyle,
    /// The one large readout a view may have.
    pub readout_xl: TypeStyle,
    /// A KeyCap's label: `value`'s typeface at `label`'s size (`design/components/KeyCap.md`).
    pub key_cap: TypeStyle,
    /// `value` at `label`'s size: the details line of a SourceItem
    /// (`design/components/SourceItem.md`).
    pub value_sm: TypeStyle,
}

/// B612 or B612 Mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typeface {
    /// B612, for labels and text.
    Sans,
    /// B612 Mono, for every number.
    Mono,
}

/// One type style: typeface, weight, size, line height and tracking.
#[derive(Clone, Copy, Debug)]
pub struct TypeStyle {
    /// B612 or B612 Mono.
    pub typeface: Typeface,
    /// Weight 700 rather than 400.
    pub bold: bool,
    /// Size in points.
    pub size: f32,
    /// Line height in points.
    pub line_height: f32,
    /// Extra space between letters, in points.
    pub letter_spacing: f32,
}

impl TypeStyle {
    /// The egui font of this style.
    #[must_use]
    pub fn font_id(&self) -> FontId {
        FontId::new(self.size, crate::fonts::family(self.typeface, self.bold))
    }

    /// The egui text format of this style in `color`.
    #[must_use]
    pub fn format(&self, color: Color32) -> TextFormat {
        TextFormat {
            font_id: self.font_id(),
            extra_letter_spacing: self.letter_spacing,
            line_height: Some(self.line_height),
            color,
            ..TextFormat::default()
        }
    }

    /// `text` set in this style and `color`, on one line.
    #[must_use]
    pub fn job(&self, text: &str, color: Color32) -> LayoutJob {
        LayoutJob::single_section(text.to_owned(), self.format(color))
    }
}

impl Tokens {
    fn parse(json: &str) -> Self {
        let file: TokenFile =
            serde_json::from_str(json).expect("design/tokens.json is valid JSON of its schema");
        let space = |name: &str| file.spacing.px(name);
        let size = |name: &str| file.size.px(name);
        let style = |name: &str| file.type_.style(name);
        let label = style("label");
        let value = style("value");
        Self {
            space: Spacing {
                s1: space("space-1"),
                s2: space("space-2"),
                s3: space("space-3"),
                s4: space("space-4"),
                s6: space("space-6"),
                s8: space("space-8"),
            },
            radius: Radius {
                r0: file.radius.px("radius-0"),
                r1: file.radius.px("radius-1"),
            },
            size: Sizes {
                control_h: size("control-h"),
                control_h_sm: size("control-h-sm"),
                pad_h: size("pad-h"),
                led: size("led"),
                fader_track: size("fader-track"),
                fader_thumb: size("fader-thumb"),
                stroke: size("stroke"),
                stroke_strong: size("stroke-strong"),
            },
            text: TypeStyles {
                label,
                label_strong: style("label-strong"),
                body: style("body"),
                body_strong: style("body-strong"),
                title: style("title"),
                value,
                value_lg: style("value-lg"),
                readout_xl: style("readout-xl"),
                key_cap: TypeStyle {
                    size: label.size,
                    line_height: label.line_height,
                    ..value
                },
                value_sm: TypeStyle {
                    size: label.size,
                    line_height: label.line_height,
                    ..value
                },
            },
        }
    }
}

#[derive(Deserialize)]
struct TokenFile {
    spacing: Group,
    radius: Group,
    size: Group,
    #[serde(rename = "type")]
    type_: TypeFile,
}

#[derive(Deserialize)]
struct Group {
    tokens: Vec<Token>,
}

#[derive(Deserialize)]
struct Token {
    name: String,
    value: String,
}

impl Group {
    fn px(&self, name: &str) -> f32 {
        let token = self
            .tokens
            .iter()
            .find(|token| token.name == name)
            .unwrap_or_else(|| panic!("design/tokens.json defines `{name}`"));
        px(&token.value)
    }
}

#[derive(Deserialize)]
struct TypeFile {
    groups: Vec<TypeGroup>,
}

#[derive(Deserialize)]
struct TypeGroup {
    family: String,
    styles: Vec<RawTypeStyle>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTypeStyle {
    name: String,
    font_size: String,
    line_height: String,
    font_weight: u32,
    #[serde(default)]
    letter_spacing: Option<String>,
}

impl TypeFile {
    fn style(&self, name: &str) -> TypeStyle {
        let (family, raw) = self
            .groups
            .iter()
            .find_map(|group| {
                let style = group.styles.iter().find(|style| style.name == name)?;
                Some((group.family.as_str(), style))
            })
            .unwrap_or_else(|| panic!("design/tokens.json defines the type style `{name}`"));
        let size = px(&raw.font_size);
        let letter_spacing = raw.letter_spacing.as_deref().map_or(0.0, |spacing| {
            let em: f32 = spacing
                .strip_suffix("em")
                .and_then(|em| em.parse().ok())
                .unwrap_or_else(|| panic!("letter spacing `{spacing}` is in em"));
            em * size
        });
        TypeStyle {
            typeface: match family {
                "mono" => Typeface::Mono,
                _ => Typeface::Sans,
            },
            bold: raw.font_weight >= 700,
            size,
            line_height: px(&raw.line_height),
            letter_spacing,
        }
    }
}

fn px(value: &str) -> f32 {
    value
        .strip_suffix("px")
        .and_then(|px| px.parse().ok())
        .unwrap_or_else(|| panic!("design token `{value}` is in px"))
}
