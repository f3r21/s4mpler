//! Sizes, spacing, radii, component measures and type styles from `design/tokens.json`.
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

/// Every size, space and type style the widgets read.
#[derive(Clone, Debug)]
pub struct Tokens {
    /// `space-1` … `space-8`.
    pub space: Spacing,
    /// `radius-0` and `radius-1`.
    pub radius: Radius,
    /// The fixed sizes of the `size` group.
    pub size: Sizes,
    /// The measures of one component or view, of the `component` group.
    pub component: ComponentSizes,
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

/// The measures of one component or view (`design/components/`).
#[derive(Clone, Copy, Debug)]
pub struct ComponentSizes {
    /// Large Pad (Play View).
    pub pad_h_large: f32,
    /// Bar in the Pad colour on a Pad.
    pub pad_bar_h: f32,
    /// Waveform well on a large Pad.
    pub pad_waveform_h: f32,
    /// Dash of a Pad's drop-target border.
    pub pad_drop_dash: f32,
    /// Gap of a Pad's drop-target border.
    pub pad_drop_gap: f32,
    /// Width and height of a glyph on a Button.
    pub button_glyph: f32,
    /// Width and height of the triangle on a Select field.
    pub select_glyph: f32,
    /// Label column of a Fader.
    pub fader_label_w: f32,
    /// Readout at the end of a Fader.
    pub fader_readout_w: f32,
    /// Fader thumb height; its width is [`Sizes::fader_thumb`].
    pub fader_thumb_h: f32,
    /// Height of the centre tick of a bipolar Fader.
    pub fader_tick_h: f32,
    /// How far a drag on an adjustable Readout goes for one step of its value.
    pub readout_drag_step: f32,
    /// Play/Stop in the Play View's transport bar.
    pub transport_play_w: f32,
    /// Position in the Play View's transport bar.
    pub transport_position_w: f32,
    /// Tempo in the Play View's transport bar.
    pub transport_tempo_w: f32,
    /// Metronome volume in the Play View's transport bar.
    pub transport_volume_w: f32,
    /// Pattern list on the left of the Play View.
    pub pattern_list_w: f32,
    /// Pads of the Play View, between the Pattern list and the right panel, which takes the
    /// rest.
    pub pad_area_w: f32,
    /// Right column of the Pad Settings: room for every Choke Group.
    pub pad_settings_right_w: f32,
    /// Swing above the Grid.
    pub swing_w: f32,
    /// Row label of the Grid.
    pub grid_label_w: f32,
    /// Row of the Grid.
    pub grid_row_h: f32,
    /// Between two rows of the Grid.
    pub grid_row_gap: f32,
    /// Least width of a Step of the Grid, which scrolls when its Steps don't fit.
    pub grid_step_min_w: f32,
    /// Between a Hit and the top and bottom of its Grid row.
    pub grid_hit_inset: f32,
    /// Dash, and gap between two, of the edge of a Hit off the Grid's Steps.
    pub grid_hit_dash: f32,
    /// Right edge of a Gate Hit in the selected Grid row, which drags its length.
    pub grid_hit_edge: f32,
    /// Width at the right end of a Gate Hit where a drag takes its edge; half of a narrower
    /// Hit.
    pub grid_hit_grab: f32,
    /// How far a drag on a Hit, or on its bar in the velocity lane, goes for one step of its
    /// velocity.
    pub velocity_drag_step: f32,
    /// Velocity lane under the Grid.
    pub velocity_lane_h: f32,
    /// How far every second beat of a Grid row is shaded from `raised` towards `panel`,
    /// from 0 to 1.
    pub grid_beat_shade: f32,
    /// How far the Step lines of a Grid row are shaded from `raised` towards `panel`, from
    /// 0 to 1.
    pub grid_step_shade: f32,
    /// Width and height of the marker on a Bank with Hits in the Pattern.
    pub bank_marker: f32,
    /// Song Entry in the Song strip.
    pub song_entry_w: f32,
    /// Repeats of the selected Song Entry in the Song strip.
    pub song_repeats_w: f32,
    /// Sources list on the left of the Chop View.
    pub source_list_w: f32,
    /// Chop Strip entry: short, so the Zoom keeps `zoom_min_h` in the Chop View.
    pub chop_strip_h: f32,
    /// Widest a Chop Strip entry gets.
    pub chop_strip_entry_max_w: f32,
    /// Overview.
    pub overview_h: f32,
    /// One Chop marker of the Overview.
    pub overview_marker_h: f32,
    /// The Zoom's well, unless the view gives the Zoom a height.
    pub zoom_h: f32,
    /// Least height of the Zoom's ruler and well together, however little room a view
    /// has left.
    pub zoom_min_h: f32,
    /// Width of a Chop edge's grab tab in the Zoom.
    pub zoom_tab_w: f32,
    /// Height of a Chop edge's grab tab in the Zoom.
    pub zoom_tab_h: f32,
    /// Least room between two times of the Zoom's ruler.
    pub zoom_ruler_spacing: f32,
    /// How far either side of the middle of a narrow Zoom frame in the Overview a drag
    /// still takes the frame, so a frame a few points wide can be grabbed.
    pub zoom_frame_grab: f32,
    /// Tint of the selected Chop's range in the Zoom, in its Pad colour, from 0 to 1.
    pub zoom_tint: f32,
    /// Tint of a selected range in the Overview and the Zoom, in `text`, from 0 to 1.
    pub selection_tint: f32,
    /// Width the main window opens at.
    pub window_w: f32,
    /// Least width of the main window.
    pub window_min_w: f32,
    /// Least height of the main window: the Play View fits it.
    pub window_min_h: f32,
    /// Height the main window opens at: it fits a 1440 × 900 screen under the menu bar,
    /// and gives large Pads room for a Chop's length and four modes.
    pub window_h: f32,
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
        let component = |name: &str| file.component.px(name);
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
            component: ComponentSizes {
                pad_h_large: component("pad-h-large"),
                pad_bar_h: component("pad-bar-h"),
                pad_waveform_h: component("pad-waveform-h"),
                pad_drop_dash: component("pad-drop-dash"),
                pad_drop_gap: component("pad-drop-gap"),
                button_glyph: component("button-glyph"),
                select_glyph: component("select-glyph"),
                fader_label_w: component("fader-label-w"),
                fader_readout_w: component("fader-readout-w"),
                fader_thumb_h: component("fader-thumb-h"),
                fader_tick_h: component("fader-tick-h"),
                readout_drag_step: component("readout-drag-step"),
                transport_play_w: component("transport-play-w"),
                transport_position_w: component("transport-position-w"),
                transport_tempo_w: component("transport-tempo-w"),
                transport_volume_w: component("transport-volume-w"),
                pattern_list_w: component("pattern-list-w"),
                pad_area_w: component("pad-area-w"),
                pad_settings_right_w: component("pad-settings-right-w"),
                swing_w: component("swing-w"),
                grid_label_w: component("grid-label-w"),
                grid_row_h: component("grid-row-h"),
                grid_row_gap: component("grid-row-gap"),
                grid_step_min_w: component("grid-step-min-w"),
                grid_hit_inset: component("grid-hit-inset"),
                grid_hit_dash: component("grid-hit-dash"),
                grid_hit_edge: component("grid-hit-edge"),
                grid_hit_grab: component("grid-hit-grab"),
                velocity_drag_step: component("velocity-drag-step"),
                velocity_lane_h: component("velocity-lane-h"),
                grid_beat_shade: file.component.fraction("grid-beat-shade"),
                grid_step_shade: file.component.fraction("grid-step-shade"),
                bank_marker: component("bank-marker"),
                song_entry_w: component("song-entry-w"),
                song_repeats_w: component("song-repeats-w"),
                source_list_w: component("source-list-w"),
                chop_strip_h: component("chop-strip-h"),
                chop_strip_entry_max_w: component("chop-strip-entry-max-w"),
                overview_h: component("overview-h"),
                overview_marker_h: component("overview-marker-h"),
                zoom_h: component("zoom-h"),
                zoom_min_h: component("zoom-min-h"),
                zoom_tab_w: component("zoom-tab-w"),
                zoom_tab_h: component("zoom-tab-h"),
                zoom_ruler_spacing: component("zoom-ruler-spacing"),
                zoom_frame_grab: component("zoom-frame-grab"),
                zoom_tint: file.component.fraction("zoom-tint"),
                selection_tint: file.component.fraction("selection-tint"),
                window_w: component("window-w"),
                window_min_w: component("window-min-w"),
                window_min_h: component("window-min-h"),
                window_h: component("window-h"),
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
    component: Group,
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
    fn value(&self, name: &str) -> &str {
        let token = self
            .tokens
            .iter()
            .find(|token| token.name == name)
            .unwrap_or_else(|| panic!("design/tokens.json defines `{name}`"));
        &token.value
    }

    fn px(&self, name: &str) -> f32 {
        px(self.value(name))
    }

    /// A token in percent, as a fraction of 1.
    fn fraction(&self, name: &str) -> f32 {
        let value = self.value(name);
        let percent: f32 = value
            .strip_suffix('%')
            .and_then(|percent| percent.parse().ok())
            .unwrap_or_else(|| panic!("design token `{value}` is in %"));
        percent / 100.0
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
