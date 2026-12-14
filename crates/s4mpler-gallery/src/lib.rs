//! The component gallery (ADR-0012): every widget of `s4mpler-ui` in each state its
//! guideline in `design/components/` lists. Each story is also a seam-5 image snapshot
//! (ADR-0010).

use std::sync::Arc;

use eframe::egui;
use s4mpler_ui::{
    BankMarker, Button, Choice, ChopMark, ChopStrip, ChopStripEntry, Fader, GestureLegend, Glyph,
    Grid, GridHit, GridRow, GridState, GridSteps, GridTick, KeyCap, KeyLegend, LaneHit, LedToggle,
    Overview, OverviewState, Pad, PadDrop, PadPosition, PadSize, PadState, PadTone, PatternItem,
    PatternItemState, Readout, Segmented, Select, SongEntryBlock, SongEntryState, SourceItem,
    SourceItemState, Unit, VelocityLane, WaveFrame, Waveform, Zoom, ZoomState, active_kit, tokens,
};

/// Room a KeyLegend story is drawn in: the Chop View's keys, the most a view lists, in
/// one row, plus padding. A gallery canvas, not a design value.
const KEY_LEGEND_STORY_SIZE: egui::Vec2 = egui::vec2(800.0, 48.0);

/// Room a Pad or KeyCap story is drawn in: one compact Pad of the Chop View's 4 × 4 grid,
/// plus padding. A gallery canvas, not a design value.
pub const STORY_SIZE: egui::Vec2 = egui::vec2(132.0, 96.0);
/// Room a large Pad's story is drawn in: one Pad of the Play View's 4 × 4 grid, plus
/// padding. A gallery canvas, not a design value.
pub const LARGE_STORY_SIZE: egui::Vec2 = egui::vec2(206.0, 150.0);
/// Room a Segmented or Select story is drawn in, an open Select's list included. A
/// gallery canvas, not a design value.
pub const CHOICE_STORY_SIZE: egui::Vec2 = egui::vec2(320.0, 160.0);

/// Room a Button story is drawn in. A gallery canvas, not a design value.
pub const BUTTON_STORY_SIZE: egui::Vec2 = egui::vec2(200.0, 58.0);
/// Width of the waveform view stories: about the Chop View's. A gallery canvas, not a
/// design value.
const WAVE_STORY_WIDTH: f32 = 640.0;
/// Room a Fader story is drawn in: about the width of the Play View's Pad Settings
/// panel, one row high, plus padding. A gallery canvas, not a design value.
pub const FADER_STORY_SIZE: egui::Vec2 = egui::vec2(560.0, 60.0);
/// Room the GestureLegend story is drawn in: about the width of the Play View's right panel,
/// two lines high, plus padding. A gallery canvas, not a design value.
pub const GESTURE_LEGEND_STORY_SIZE: egui::Vec2 = egui::vec2(WAVE_STORY_WIDTH, 76.0);
/// Room a Readout or LedToggle story is drawn in: one control, plus padding. A gallery
/// canvas, not a design value.
pub const CONTROL_STORY_SIZE: egui::Vec2 = egui::vec2(180.0, 60.0);

/// Room a SourceItem story is drawn in: the Sources list's width, one row high, plus
/// padding. A gallery canvas, not a design value.
fn source_item_story_size() -> egui::Vec2 {
    egui::vec2(tokens().component.source_list_w, 88.0)
}

/// Room a PatternItem story is drawn in: the Pattern list's width, one row high, plus
/// padding. A gallery canvas, not a design value.
fn pattern_item_story_size() -> egui::Vec2 {
    let padding = 2.0 * tokens().space.s4;
    egui::vec2(tokens().component.pattern_list_w + padding, 78.0)
}

/// Room a SongEntryBlock story is drawn in: one block, plus padding. A gallery canvas, not a
/// design value.
fn song_entry_story_size() -> egui::Vec2 {
    let padding = 2.0 * tokens().space.s4;
    egui::vec2(tokens().component.song_entry_w + padding, 74.0)
}

/// One widget in one state.
#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    /// Unique name, also the snapshot's file name: `<component>_<state>`.
    pub name: &'static str,
    /// The component's guideline, `design/components/<component>.md`.
    pub component: &'static str,
    /// The accessible name of the part the snapshot test gives keyboard focus, for a
    /// widget whose inputs hold no [`Interaction`]. In the gallery app, the user does it.
    pub focus: Option<&'static str>,
    /// The widget's inputs, editable in the gallery.
    pub input: StoryInput,
}

/// The inputs of a story's widget.
#[derive(Clone, Debug, PartialEq)]
pub enum StoryInput {
    /// A Pad in one of its sizes.
    Pad(PadState, PadSize),
    /// A KeyCap and its key.
    KeyCap(String),
    /// A KeyLegend and its keys: each a cap and what the key does.
    KeyLegend(Vec<(String, String)>),
    /// A Segmented, its options and the one that is on.
    Segmented {
        /// The options.
        choices: Vec<Choice<String>>,
        /// The value of the option that is on.
        value: String,
        /// What the pointer or the keyboard does to the option that is on.
        interaction: Interaction,
    },
    /// The legend of the Bank markers.
    BankMarker(String),
    /// A GestureLegend and its gestures: each a gesture and what it does.
    GestureLegend(Vec<(String, String)>),
    /// A Grid, of one row in the stories of a Grid row.
    Grid {
        /// What it shows.
        state: GridState,
        /// What the pointer, at its middle, or the keyboard does to its Steps.
        interaction: Interaction,
    },
    /// A Select, its options, the chosen one, and whether its list is open.
    Select {
        /// The options.
        choices: Vec<Choice<String>>,
        /// The value of the chosen option.
        value: String,
        /// The list of options is open.
        open: bool,
        /// The field can be clicked.
        enabled: bool,
        /// What the pointer or the keyboard does to the field.
        interaction: Interaction,
    },
    /// A row of the Sources list.
    SourceItem(SourceItemState),
    /// A row of the Pattern list.
    PatternItem {
        /// What it shows.
        state: PatternItemState,
        /// The name being typed into it, and whether Return refused it; `None` while it
        /// shows its name.
        renaming: Option<(String, bool)>,
        /// What the pointer does to it.
        interaction: Interaction,
    },
    /// A block of the Song strip.
    SongEntry {
        /// What it shows.
        state: SongEntryState,
        /// What the pointer does to it.
        interaction: Interaction,
    },
    /// A Button.
    Button(ButtonStory),
    /// An Overview of the story Source.
    Overview(OverviewState),
    /// A Zoom on the story Source.
    Zoom(ZoomState),
    /// A Chop Strip of the story Source's Chops.
    ChopStrip(Vec<ChopStripEntry>),
    /// A Fader for one of the Pad Settings.
    Fader {
        /// Which Pad Setting the Fader sets, which gives its name, unit and range.
        setting: FaderSetting,
        /// The value it shows.
        value: f32,
        /// The Fader has keyboard focus.
        focused: bool,
    },
    /// A Readout that only shows `text`, live or not: the transport's Position.
    Position {
        /// What it shows.
        text: String,
        /// What it shows is happening now.
        live: bool,
    },
    /// An adjustable Readout of the Project Tempo.
    Tempo {
        /// The value it shows, in BPM.
        bpm: f32,
        /// What the pointer or the keyboard does to it.
        interaction: Interaction,
    },
    /// An editable Readout of a cutoff.
    Readout {
        /// The value it shows, in Hz.
        value: f32,
        /// The text being typed into it, and whether Return refused it; `None` while
        /// it shows its value.
        typing: Option<(String, bool)>,
    },
    /// A LedToggle.
    LedToggle {
        /// The label.
        label: String,
        /// The LED is on.
        on: bool,
        /// The toggle can be clicked.
        enabled: bool,
        /// The toggle has keyboard focus.
        focused: bool,
        /// The shortcut's KeyCap.
        shortcut: Option<String>,
    },
}

/// What the snapshot test does to a story's widget before its picture: the states
/// that need the pointer or keyboard focus. In the gallery app, the user does it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interaction {
    /// Nothing: the widget at rest.
    #[default]
    None,
    /// The pointer is over the widget.
    Hover,
    /// The primary button is held down on the widget.
    Press,
    /// The widget has keyboard focus.
    Focus,
}

/// The inputs of a Button story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonStory {
    /// The label, also the accessible name.
    pub label: String,
    /// Shows only the glyph.
    pub icon_only: bool,
    /// The glyph at the left.
    pub glyph: Option<Glyph>,
    /// The shortcut's KeyCap.
    pub shortcut: Option<String>,
    /// Latched (on).
    pub latched: bool,
    /// A destructive command.
    pub danger: bool,
    /// Can be clicked.
    pub enabled: bool,
    /// What it controls is happening now.
    pub live: bool,
    /// What the pointer or the keyboard does to it.
    pub interaction: Interaction,
}

impl ButtonStory {
    fn labelled(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            icon_only: false,
            glyph: None,
            shortcut: None,
            latched: false,
            danger: false,
            enabled: true,
            live: false,
            interaction: Interaction::None,
        }
    }

    fn button(&self) -> Button<'_> {
        let mut button = match (self.icon_only, self.glyph) {
            (true, Some(glyph)) => Button::icon(&self.label, glyph),
            (_, Some(glyph)) => Button::new(&self.label).glyph(glyph),
            (_, None) => Button::new(&self.label),
        };
        if let Some(key) = &self.shortcut {
            button = button.shortcut(key);
        }
        if self.danger {
            button = button.danger();
        }
        button
            .latched(self.latched)
            .enabled(self.enabled)
            .live(self.live)
    }
}

/// The made-up Source of the waveform stories: 4 s at 48 kHz of a decaying, beating tone
/// struck every second, computed per column rather than from samples; at sample zoom, a
/// 300 Hz sine within that envelope.
struct StorySource;

/// The story Source's frames per second.
const STORY_RATE: u32 = 48_000;

impl Waveform for StorySource {
    fn length(&self) -> WaveFrame {
        WaveFrame(4 * u64::from(STORY_RATE))
    }

    fn peaks(&self, start: f64, end: f64, columns: &mut [[f32; 2]]) {
        let per_column = (end - start) / columns.len().max(1) as f64;
        for (index, column) in columns.iter_mut().enumerate() {
            let seconds = (start + per_column * (index as f64 + 0.5)) / f64::from(STORY_RATE);
            let since_hit = seconds.fract() as f32;
            let beat = 0.4 + 0.6 * (seconds as f32 * 23.0).sin().abs();
            let level = 0.9 * (-3.0 * since_hit).exp() * beat;
            *column = [-level, level * 0.9];
        }
    }

    fn sample(&self, WaveFrame(frame): WaveFrame) -> f32 {
        let seconds = frame as f64 / f64::from(STORY_RATE);
        let since_hit = seconds.fract() as f32;
        let level = 0.9 * (-3.0 * since_hit).exp();
        level * (std::f64::consts::TAU * 300.0 * seconds).sin() as f32
    }
}

/// A Chop of the story Source from `start` to `end` seconds, on Pad A`number`.
fn story_chop(number: u8, start: f64, end: f64, selected: bool) -> ChopMark {
    let frames = |seconds: f64| WaveFrame((seconds * f64::from(STORY_RATE)) as u64);
    ChopMark {
        pad: format!("A{number}"),
        position: PadPosition::new(number).expect("story Pads are positions 1 to 16"),
        start: frames(start),
        end: frames(end),
        selected,
    }
}

/// The story Source's Chops: A1, A2 overlapping A1, the selected A4, and A5.
fn story_chops() -> Vec<ChopMark> {
    vec![
        story_chop(1, 0.0, 0.9, false),
        story_chop(2, 0.6, 1.4, false),
        story_chop(4, 1.6, 2.2, true),
        story_chop(5, 3.0, 3.9, false),
    ]
}

/// The Chop Strip entries of the story Source's Chops, with the playhead at `playhead`
/// seconds.
fn strip_entries(playhead: Option<f64>) -> Vec<ChopStripEntry> {
    story_chops()
        .into_iter()
        .map(|chop| ChopStripEntry {
            length: format!(
                "{:.0} ms",
                (chop.end.0 - chop.start.0) as f64 * 1000.0 / f64::from(STORY_RATE)
            ),
            playhead: playhead.map(|seconds| WaveFrame((seconds * f64::from(STORY_RATE)) as u64)),
            chop,
        })
        .collect()
}

/// The Zoom on the selected story Chop, with a Chop-length of margin on each side, and
/// `selection` selected.
fn story_zoom(selected: bool, selection: Option<[WaveFrame; 2]>) -> ZoomState {
    let chops: Vec<ChopMark> = story_chops()
        .into_iter()
        .map(|chop| ChopMark {
            selected: selected && chop.selected,
            ..chop
        })
        .collect();
    let rate = u64::from(STORY_RATE);
    ZoomState {
        length: StorySource.length(),
        start: WaveFrame(rate),
        end: WaveFrame(rate * 28 / 10),
        sample_rate: STORY_RATE,
        chops,
        selection,
        playhead: Some(WaveFrame(rate * 19 / 10)),
    }
}

/// The Zoom at sample zoom: 48 frames around the start of the selected story Chop.
fn story_zoom_samples() -> ZoomState {
    let start = story_chops()
        .into_iter()
        .find(|chop| chop.selected)
        .map_or(0, |chop| chop.start.0);
    ZoomState {
        start: WaveFrame(start - 24),
        end: WaveFrame(start + 24),
        playhead: None,
        ..story_zoom(true, None)
    }
}

/// The Overview of the story Source with the Zoom framed and `selection` selected.
fn story_overview(selection: Option<[WaveFrame; 2]>) -> OverviewState {
    let rate = u64::from(STORY_RATE);
    OverviewState {
        length: StorySource.length(),
        chops: story_chops(),
        zoom: Some([WaveFrame(rate), WaveFrame(rate * 28 / 10)]),
        selection,
        playhead: Some(WaveFrame(rate * 19 / 10)),
    }
}

/// A range selected across the story Source, from 2.3 s to 2.6 s: past the selected
/// Chop's end, between Chops.
fn story_range() -> [WaveFrame; 2] {
    let rate = u64::from(STORY_RATE);
    [WaveFrame(rate * 23 / 10), WaveFrame(rate * 26 / 10)]
}

/// One story per Button state of `design/components/Button.md` that shows without a
/// pointer or focus: rest, latched, danger, disabled, the transport's glyph with its
/// key, at rest and playing, and the Zoom's glyph alone.
fn button_stories() -> Vec<Story> {
    let story = |name, input| Story {
        name,
        component: "Button",
        focus: None,
        input: StoryInput::Button(input),
    };
    let transport = ButtonStory {
        icon_only: true,
        glyph: Some(Glyph::Play),
        shortcut: Some("Space".to_owned()),
        ..ButtonStory::labelled("Play")
    };
    vec![
        story("button", ButtonStory::labelled("TAP CHOP")),
        story(
            "button_latched",
            ButtonStory {
                latched: true,
                ..ButtonStory::labelled("SNAP")
            },
        ),
        story(
            "button_danger",
            ButtonStory {
                danger: true,
                ..ButtonStory::labelled("DELETE CHOP")
            },
        ),
        story(
            "button_disabled",
            ButtonStory {
                enabled: false,
                shortcut: Some("Return".to_owned()),
                ..ButtonStory::labelled("MAKE CHOP")
            },
        ),
        story("button_glyph", transport.clone()),
        story(
            "button_hover",
            ButtonStory {
                interaction: Interaction::Hover,
                ..ButtonStory::labelled("TAP CHOP")
            },
        ),
        story(
            "button_pressed",
            ButtonStory {
                interaction: Interaction::Press,
                ..ButtonStory::labelled("TAP CHOP")
            },
        ),
        story(
            "button_focused",
            ButtonStory {
                interaction: Interaction::Focus,
                ..ButtonStory::labelled("TAP CHOP")
            },
        ),
        story(
            "button_glyph_live",
            ButtonStory {
                label: "Stop".to_owned(),
                glyph: Some(Glyph::Stop),
                live: true,
                ..transport.clone()
            },
        ),
        story(
            "button_glyph_zoom",
            ButtonStory {
                label: "Zoom in".to_owned(),
                glyph: Some(Glyph::Plus),
                shortcut: None,
                ..transport.clone()
            },
        ),
        story(
            "button_glyph_arrow_left",
            ButtonStory {
                label: "Move left".to_owned(),
                glyph: Some(Glyph::ArrowLeft),
                shortcut: None,
                ..transport.clone()
            },
        ),
        story(
            "button_glyph_arrow_right",
            ButtonStory {
                label: "Move right".to_owned(),
                glyph: Some(Glyph::ArrowRight),
                shortcut: None,
                ..transport
            },
        ),
    ]
}

/// The Pad Settings the Fader stories show, as the Play View's Pad Settings panel sets
/// them up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaderSetting {
    /// Volume: −60 to +6 dB, silent at the left end.
    Volume,
    /// Pan: bipolar, L100 to R100.
    Pan,
    /// Fine tune: bipolar, −100 to +100 ct.
    Cents,
    /// Cutoff: logarithmic, 20 Hz to 20 kHz.
    Cutoff,
}

impl FaderSetting {
    /// The Fader for this setting, setting `value`, in Pad A4's colour.
    fn fader<'a>(self, value: &'a mut f32, kit: &s4mpler_ui::Kit) -> Fader<'a> {
        let position = PadPosition::new(4).expect("4 is a Pad position");
        let color = kit.pad_color(position, PadTone::Bright);
        let fader = match self {
            Self::Volume => Fader::new("VOLUME", value, -60.0..=6.0, Unit::Decibels)
                .silent_at_min()
                .default_value(0.0),
            Self::Pan => Fader::new("PAN", value, -100.0..=100.0, Unit::Pan)
                .bipolar()
                .integer()
                .default_value(0.0),
            Self::Cents => Fader::new("FINE", value, -100.0..=100.0, Unit::Cents)
                .bipolar()
                .integer()
                .default_value(0.0),
            Self::Cutoff => Fader::new("CUTOFF", value, 20.0..=20_000.0, Unit::Hertz)
                .log()
                .default_value(20_000.0),
        };
        fader.color(color)
    }
}

/// A made-up Chop waveform for the stories: a decaying, beating tone in 64 columns.
fn story_waveform() -> Arc<[[f32; 2]]> {
    (0..64_u8)
        .map(|column| {
            let at = f32::from(column);
            let level = 0.9 * (1.0 - at / 80.0) * (0.35 + 0.65 * (at * 0.45).sin().abs());
            [-level, level * 0.9]
        })
        .collect()
}

/// Every story, in gallery order.
#[must_use]
pub fn stories() -> Vec<Story> {
    let mut stories = unfocused_stories();
    let focused = [
        ("pad_focused", "pad_filled", "Pad A5, key Q, Chop 3.17 s"),
        (
            "pad_large_focused",
            "pad_large_filled",
            "Pad A5, key Q, Chop 3.17 s",
        ),
        (
            "source_item_focused",
            "source_item_other",
            "Drum take 07.flac, 1:05 · 48 kHz · stereo · 3 Chops",
        ),
        (
            "select_option_focused",
            "select_open",
            "MacBook Pro Speakers",
        ),
        (
            "select_chosen_option_focused",
            "select_open",
            "Studio Display Speakers",
        ),
        (
            "pattern_item_focused",
            "pattern_item",
            "Pattern 03, Break, 1 BAR · 7/8",
        ),
        (
            "song_entry_focused",
            "song_entry",
            "Song Entry 02, Chorus, P02, ×2",
        ),
        ("readout_focused", "readout_showing", "CUTOFF"),
        ("overview_focused", "overview", "Overview"),
        ("zoom_focused", "zoom", "Zoom"),
        ("zoom_edge_focused", "zoom", "Chop A4 start"),
        ("chop_strip_focused", "chop_strip", "Chop A2, 800 ms"),
    ]
    .map(|(name, of, focus)| {
        let story = stories.iter().find(|story| story.name == of);
        Story {
            name,
            focus: Some(focus),
            ..story.expect("the story at rest exists").clone()
        }
    });
    stories.extend(focused);
    stories
}

/// The stories whose inputs say all there is to their state.
fn unfocused_stories() -> Vec<Story> {
    let position = |number| PadPosition::new(number).expect("story Pads are positions 1 to 16");
    let filled = |name: &str, key: &str, number| PadState {
        chop: Some("3.17 s".to_owned()),
        waveform: story_waveform(),
        ..PadState::empty(name, key, position(number))
    };
    // Each state of `design/components/Pad.md`, as (compact story, large story, state).
    let pad_states = [
        (
            "pad_empty",
            "pad_large_empty",
            PadState::empty("B5", "Q", position(5)),
        ),
        ("pad_filled", "pad_large_filled", filled("A5", "Q", 5)),
        // Every mode at once: more text than the Pad is wide. It ends in "…" on a compact Pad
        // and goes on to the next line on a large one.
        (
            "pad_modes",
            "pad_large_modes",
            PadState {
                chop: Some("500 ms".to_owned()),
                modes: "Gate · Poly · Loop · Rev · Choke 1".to_owned(),
                ..filled("A8", "R", 8)
            },
        ),
        (
            "pad_selected",
            "pad_large_selected",
            PadState {
                selected: true,
                ..filled("A4", "4", 4)
            },
        ),
        (
            "pad_sounding",
            "pad_large_sounding",
            PadState {
                sounding: true,
                ..filled("A2", "2", 2)
            },
        ),
        (
            "pad_drop_move",
            "pad_large_drop_move",
            PadState {
                drop: Some(PadDrop::Move),
                ..PadState::empty("A11", "D", position(11))
            },
        ),
        (
            "pad_drop_swap",
            "pad_large_drop_swap",
            PadState {
                drop: Some(PadDrop::Swap),
                ..filled("A7", "E", 7)
            },
        ),
        (
            "pad_source_missing",
            "pad_large_source_missing",
            PadState {
                source_missing: true,
                ..filled("A9", "A", 9)
            },
        ),
    ];
    let pad = |name, state, size| Story {
        name,
        component: "Pad",
        focus: None,
        input: StoryInput::Pad(state, size),
    };
    let compact = pad_states
        .iter()
        .map(|(name, _, state)| pad(*name, state.clone(), PadSize::Compact));
    let large = pad_states
        .iter()
        .map(|(_, name, state)| pad(*name, state.clone(), PadSize::Large));
    compact
        .chain(large)
        .chain([
            Story {
                name: "keycap",
                component: "KeyCap",
                focus: None,
                input: StoryInput::KeyCap("Q".to_owned()),
            },
            Story {
                name: "key_legend",
                component: "KeyLegend",
                focus: None,
                input: StoryInput::KeyLegend(
                    [
                        ("Space", "PLAY"),
                        ("T", "TAP"),
                        ("Return", "MAKE CHOP"),
                        ("1–V", "PADS"),
                        ("⇧ + key", "STOP PAD"),
                        ("← →", "BANK"),
                        ("⌘Z", "UNDO"),
                        ("⌘1 ⌘2", "VIEW"),
                    ]
                    .map(|(cap, action)| (cap.to_owned(), action.to_owned()))
                    .to_vec(),
                ),
            },
        ])
        .chain([
            source_item(
                "source_item_shown",
                SourceItemState {
                    shown: true,
                    ..source(
                        "Strings and keys.aiff",
                        "3:18 · 44.1 kHz · stereo · 6 Chops",
                    )
                },
            ),
            source_item(
                "source_item_other",
                source("Drum take 07.flac", "1:05 · 48 kHz · stereo · 3 Chops"),
            ),
            source_item(
                "source_item_missing",
                SourceItemState {
                    missing: true,
                    ..source("Street ambience.wav", "Missing from sources/")
                },
            ),
            pattern_item("pattern_item", pattern(3, "Break", "1 BAR · 7/8")),
            pattern_item_with(
                "pattern_item_hover",
                pattern(3, "Break", "1 BAR · 7/8"),
                None,
                Interaction::Hover,
            ),
            pattern_item_with(
                "pattern_item_pressed",
                pattern(3, "Break", "1 BAR · 7/8"),
                None,
                Interaction::Press,
            ),
            pattern_item(
                "pattern_item_current",
                PatternItemState {
                    current: true,
                    ..pattern(1, "Verse", "2 BARS · 4/4")
                },
            ),
            pattern_item(
                "pattern_item_playing",
                PatternItemState {
                    current: true,
                    playing: true,
                    ..pattern(1, "Verse", "2 BARS · 4/4")
                },
            ),
            pattern_item(
                "pattern_item_next",
                PatternItemState {
                    next: true,
                    ..pattern(2, "Chorus with a long name", "2 BARS · 4/4")
                },
            ),
            pattern_item_with(
                "pattern_item_renaming",
                PatternItemState {
                    current: true,
                    ..pattern(1, "Verse", "2 BARS · 4/4")
                },
                Some(("Verse", false)),
                Interaction::None,
            ),
            pattern_item_with(
                "pattern_item_invalid_name",
                PatternItemState {
                    current: true,
                    ..pattern(1, "Verse", "2 BARS · 4/4")
                },
                Some(("", true)),
                Interaction::None,
            ),
            song_entry("song_entry", chorus_entry(), Interaction::None),
            song_entry("song_entry_hover", chorus_entry(), Interaction::Hover),
            song_entry("song_entry_pressed", chorus_entry(), Interaction::Press),
            song_entry(
                "song_entry_selected",
                SongEntryState {
                    selected: true,
                    ..chorus_entry()
                },
                Interaction::None,
            ),
            song_entry(
                "song_entry_playing",
                SongEntryState {
                    playing: true,
                    ..chorus_entry()
                },
                Interaction::None,
            ),
            song_entry(
                "song_entry_long_name",
                SongEntryState {
                    number: 256,
                    name: "Chorus with a long name".to_owned(),
                    repeats: 99,
                    ..chorus_entry()
                },
                Interaction::None,
            ),
            segmented(
                "segmented",
                vec![
                    Choice::new("one-shot".to_owned(), "ONE-SHOT"),
                    Choice::new("gate".to_owned(), "GATE"),
                ],
                "one-shot",
            ),
            segmented("segmented_numeric", buffer_sizes(), "128"),
            segmented(
                "segmented_disabled",
                buffer_sizes()
                    .into_iter()
                    .map(|choice| {
                        let enabled = choice.value != "64" && choice.value != "128";
                        choice.enabled(enabled)
                    })
                    .collect(),
                "256",
            ),
            Story {
                name: "segmented_focused",
                input: StoryInput::Segmented {
                    choices: vec![
                        Choice::new("one-shot".to_owned(), "ONE-SHOT"),
                        Choice::new("gate".to_owned(), "GATE"),
                    ],
                    value: "one-shot".to_owned(),
                    interaction: Interaction::Focus,
                },
                component: "Segmented",
                focus: None,
            },
            segmented(
                "segmented_marked",
                ["A", "B", "C", "D"]
                    .map(|bank| {
                        let choice = Choice::new(bank.to_owned(), bank);
                        match bank {
                            "A" | "C" => choice.marked("Hits in Pattern"),
                            _ => choice,
                        }
                    })
                    .to_vec(),
                "A",
            ),
            Story {
                name: "bank_marker",
                component: "BankMarker",
                focus: None,
                input: StoryInput::BankMarker("HITS IN PATTERN".to_owned()),
            },
            select("select", false),
            select("select_open", true),
            select_with("select_hover", false, true, Interaction::Hover),
            select_with("select_pressed", false, true, Interaction::Press),
            select_with("select_disabled", false, false, Interaction::None),
            select_with("select_focused", false, true, Interaction::Focus),
            fader("fader_rest", FaderSetting::Volume, -3.0, false),
            fader("fader_at_default", FaderSetting::Volume, 0.0, false),
            fader(
                "fader_silent",
                FaderSetting::Volume,
                f32::NEG_INFINITY,
                false,
            ),
            fader("fader_bipolar", FaderSetting::Pan, -10.0, false),
            fader("fader_bipolar_right", FaderSetting::Cents, 15.0, false),
            fader("fader_log", FaderSetting::Cutoff, 3500.0, false),
            fader("fader_focused", FaderSetting::Volume, -3.0, true),
            readout("readout_showing", None),
            readout("readout_editing", Some(("3.5k", false))),
            readout("readout_invalid", Some(("3.5q", true))),
            position_readout("readout_stopped", "1.1.1", false),
            position_readout("readout_live", "2.3.2", true),
            tempo("readout_adjustable", 93.7, Interaction::None),
            tempo("readout_at_default", 120.0, Interaction::None),
            tempo("readout_adjustable_focused", 93.7, Interaction::Focus),
            led_toggle("led_toggle_off", "LOOP", false, true, false),
            led_toggle("led_toggle_on", "LOOP", true, true, false),
            led_toggle("led_toggle_disabled", "SYNC TO BPM", false, false, false),
            led_toggle("led_toggle_focused", "REVERSE", false, true, true),
            led_toggle_with_key("led_toggle_shortcut", "METRONOME", "M", true, true),
            led_toggle_with_key(
                "led_toggle_shortcut_disabled",
                "OVERDUB",
                "Return",
                false,
                false,
            ),
        ])
        .chain(button_stories())
        .chain(grid_stories())
        .chain(velocity_lane_stories())
        .chain([Story {
            name: "gesture_legend",
            component: "GestureLegend",
            focus: None,
            input: StoryInput::GestureLegend(
                [
                    ("CLICK STEP", "ADD OR REMOVE HIT"),
                    ("DRAG HIT ↕", "VELOCITY"),
                    ("DRAG HIT'S RIGHT EDGE", "LENGTH (GATE)"),
                    ("⇧", "FINE"),
                    ("CLICK ROW", "SELECT PAD"),
                ]
                .map(|(gesture, effect)| (gesture.to_owned(), effect.to_owned()))
                .into(),
            ),
        }])
        .chain([
            Story {
                name: "overview",
                component: "Overview",
                focus: None,
                input: StoryInput::Overview(story_overview(None)),
            },
            Story {
                name: "overview_range_selected",
                component: "Overview",
                focus: None,
                input: StoryInput::Overview(story_overview(Some(story_range()))),
            },
            Story {
                name: "zoom",
                component: "Zoom",
                focus: None,
                input: StoryInput::Zoom(story_zoom(true, None)),
            },
            Story {
                name: "zoom_no_selection",
                component: "Zoom",
                focus: None,
                input: StoryInput::Zoom(story_zoom(false, None)),
            },
            Story {
                name: "zoom_range_selected",
                component: "Zoom",
                focus: None,
                input: StoryInput::Zoom(story_zoom(true, Some(story_range()))),
            },
            Story {
                name: "zoom_samples",
                component: "Zoom",
                focus: None,
                input: StoryInput::Zoom(story_zoom_samples()),
            },
            Story {
                name: "chop_strip",
                component: "ChopStrip",
                focus: None,
                input: StoryInput::ChopStrip(strip_entries(None)),
            },
            Story {
                name: "chop_strip_playing",
                component: "ChopStrip",
                focus: None,
                input: StoryInput::ChopStrip(strip_entries(Some(1.9))),
            },
            Story {
                name: "chop_strip_empty",
                component: "ChopStrip",
                focus: None,
                input: StoryInput::ChopStrip(Vec::new()),
            },
        ])
        .collect()
}

/// Ticks in a bar of 4/4 of the Grid stories, at 960 to a quarter note.
const STORY_BAR: u32 = 3_840;
/// Ticks in a Step of the Grid stories, 1/16.
const STORY_STEP: u32 = 240;

/// Rows of Pads A1 to A`rows`, A2 selected, the last four empty in a whole Bank.
fn grid_rows(rows: u8) -> Vec<GridRow> {
    let keys = "1234QWERASDFZXCV".chars();
    (1..=rows)
        .zip(keys)
        .map(|(number, key)| GridRow {
            pad: format!("A{number}"),
            key: key.to_string(),
            position: PadPosition::new(number).expect("story Pads are positions 1 to 16"),
            filled: number <= 12,
            selected: rows > 1 && number == 2,
        })
        .collect()
}

/// `bars` bars of 4/4 in Steps of 1/16, with `rows` and `hits`.
fn story_grid(bars: u32, rows: Vec<GridRow>, hits: Vec<GridHit>) -> GridState {
    GridState {
        steps: GridSteps {
            length: GridTick(bars * STORY_BAR),
            bar: GridTick(STORY_BAR),
            beat: GridTick(STORY_BAR / 4),
            step: GridTick(STORY_STEP),
        },
        rows,
        hits,
        playhead: None,
        lane: None,
    }
}

/// The velocity lane of Pad A2 with Hits of `velocities`, every second one, in Steps of
/// `step` ticks, under its row.
fn lane_grid(step: u32, velocities: &[u8]) -> GridState {
    let row = GridRow {
        selected: true,
        ..grid_rows(2).remove(1)
    };
    let position = row.position;
    let ticks = (0..).map(|n| 2 * n * step);
    let hits: Vec<LaneHit> = ticks
        .zip(velocities)
        .map(|(tick, &velocity)| LaneHit {
            tick: GridTick(tick),
            velocity,
        })
        .collect();
    let in_row = hits
        .iter()
        .map(|hit| story_hit(0, hit.tick.0, hit.velocity));
    let mut state = story_grid(1, vec![row], in_row.collect());
    state.steps.step = GridTick(step);
    state.lane = Some(VelocityLane {
        pad: "A2".to_owned(),
        position,
        hits,
        default: 100,
    });
    state
}

/// A Hit of the Pad in `row`, one Step long.
fn story_hit(row: usize, tick: u32, velocity: u8) -> GridHit {
    GridHit {
        row,
        tick: GridTick(tick),
        length: None,
        velocity,
    }
}

/// One story per state of `design/components/VelocityLane.md`.
fn velocity_lane_stories() -> Vec<Story> {
    let story = |name, focus, state| Story {
        name,
        component: "VelocityLane",
        focus,
        input: StoryInput::Grid {
            state,
            interaction: Interaction::None,
        },
    };
    let velocities = [127, 100, 64, 30, 1, 110];
    // Every Step of 1/32 has a Hit, so its bars are narrower than three figures.
    let mut crowded = lane_grid(STORY_STEP / 2, &[100; 16]);
    if let Some(lane) = &mut crowded.lane {
        let between = lane.hits.clone().into_iter().map(|hit| LaneHit {
            tick: GridTick(hit.tick.0 + STORY_STEP / 2),
            velocity: 96,
        });
        lane.hits.extend(between);
        lane.hits.sort_by_key(|hit| hit.tick);
    }
    let lane = || lane_grid(STORY_STEP, &velocities);
    vec![
        story("velocity_lane", None, lane()),
        story("velocity_lane_empty", None, lane_grid(STORY_STEP, &[])),
        story("velocity_lane_crowded", None, crowded),
        story("velocity_lane_focused", Some("Velocity lane"), lane()),
    ]
}

/// One story per state of `design/components/Grid.md`, then of `GridRow.md`.
fn grid_stories() -> Vec<Story> {
    let story = |name, component, state, interaction| Story {
        name,
        component,
        focus: None,
        input: StoryInput::Grid { state, interaction },
    };
    let pattern = |bars| {
        let gate = GridHit {
            length: Some(GridTick(4 * STORY_STEP)),
            ..story_hit(1, 4 * STORY_STEP, 100)
        };
        let mut hits = vec![gate];
        for bar in 0..bars {
            let at = |step: u32| bar * STORY_BAR + step * STORY_STEP;
            hits.extend([0, 6, 10].map(|step| story_hit(0, at(step), 110)));
            hits.extend([4, 12].map(|step| story_hit(3, at(step), 90)));
            hits.extend((0..8).map(|n| story_hit(8, at(2 * n), if n % 2 == 0 { 100 } else { 45 })));
        }
        hits.sort_by_key(|hit| hit.tick);
        story_grid(bars, grid_rows(16), hits)
    };
    let playing = |bars, tick| GridState {
        playhead: Some(GridTick(tick)),
        ..pattern(bars)
    };
    let row = |selected, hits| {
        let mut rows = grid_rows(1);
        rows[0].selected = selected;
        story_grid(1, rows, hits)
    };
    let mut empty = row(false, Vec::new());
    empty.rows[0].filled = false;
    let gate = GridHit {
        length: Some(GridTick(3 * STORY_STEP)),
        ..story_hit(0, 4 * STORY_STEP, 100)
    };
    let hits = vec![
        story_hit(0, 0, 127),
        story_hit(0, 2 * STORY_STEP, 100),
        story_hit(0, 4 * STORY_STEP, 30),
    ];
    let off_grid = vec![story_hit(0, 0, 100), story_hit(0, 5 * STORY_STEP + 100, 80)];
    let none = Interaction::None;
    vec![
        story("grid", "Grid", pattern(1), none),
        story("grid_playing", "Grid", playing(1, 2_500), none),
        // The playhead is on the second page.
        story("grid_scrolling", "Grid", playing(4, 9_000), none),
        story("grid_focused", "Grid", pattern(1), Interaction::Focus),
        story("grid_row_empty", "GridRow", empty, none),
        story("grid_row_hits", "GridRow", row(false, hits.clone()), none),
        story("grid_row_gate", "GridRow", row(false, vec![gate]), none),
        story(
            "grid_row_gate_selected",
            "GridRow",
            row(true, vec![gate]),
            none,
        ),
        story(
            "grid_row_selected",
            "GridRow",
            row(true, hits.clone()),
            none,
        ),
        story(
            "grid_row_hover",
            "GridRow",
            row(false, hits),
            Interaction::Hover,
        ),
        story(
            "grid_row_off_grid",
            "GridRow",
            row(false, off_grid.clone()),
            none,
        ),
        story(
            "grid_row_off_grid_selected",
            "GridRow",
            row(true, off_grid),
            none,
        ),
    ]
}

fn fader(name: &'static str, setting: FaderSetting, value: f32, focused: bool) -> Story {
    Story {
        name,
        component: "Fader",
        focus: None,
        input: StoryInput::Fader {
            setting,
            value,
            focused,
        },
    }
}

/// A Readout of a 3.5 kHz cutoff, showing it or with `typing` typed into it.
fn readout(name: &'static str, typing: Option<(&str, bool)>) -> Story {
    Story {
        name,
        component: "Readout",
        focus: None,
        input: StoryInput::Readout {
            value: 3500.0,
            typing: typing.map(|(text, invalid)| (text.to_owned(), invalid)),
        },
    }
}

fn led_toggle(name: &'static str, label: &str, on: bool, enabled: bool, focused: bool) -> Story {
    Story {
        name,
        component: "LedToggle",
        focus: None,
        input: StoryInput::LedToggle {
            label: label.to_owned(),
            on,
            enabled,
            focused,
            shortcut: None,
        },
    }
}

/// The LedToggle of the transport labelled `label`, with its shortcut `key`.
fn led_toggle_with_key(
    name: &'static str,
    label: &str,
    key: &str,
    on: bool,
    enabled: bool,
) -> Story {
    Story {
        name,
        component: "LedToggle",
        focus: None,
        input: StoryInput::LedToggle {
            label: label.to_owned(),
            on,
            enabled,
            focused: false,
            shortcut: Some(key.to_owned()),
        },
    }
}

/// The transport's Position, `live` while a Pattern plays.
fn position_readout(name: &'static str, text: &str, live: bool) -> Story {
    Story {
        name,
        component: "Readout",
        focus: None,
        input: StoryInput::Position {
            text: text.to_owned(),
            live,
        },
    }
}

/// The Project Tempo at `bpm`, with `interaction` done to it.
fn tempo(name: &'static str, bpm: f32, interaction: Interaction) -> Story {
    Story {
        name,
        component: "Readout",
        focus: None,
        input: StoryInput::Tempo { bpm, interaction },
    }
}

/// A Source that is not shown and not missing.
fn source(name: &str, details: &str) -> SourceItemState {
    SourceItemState {
        name: name.to_owned(),
        details: details.to_owned(),
        shown: false,
        missing: false,
    }
}

fn source_item(name: &'static str, state: SourceItemState) -> Story {
    Story {
        name,
        component: "SourceItem",
        focus: None,
        input: StoryInput::SourceItem(state),
    }
}

/// A Pattern that is not current, playing or queued.
fn pattern(number: usize, name: &str, details: &str) -> PatternItemState {
    PatternItemState {
        number,
        name: name.to_owned(),
        details: details.to_owned(),
        current: false,
        playing: false,
        next: false,
    }
}

fn pattern_item(name: &'static str, state: PatternItemState) -> Story {
    pattern_item_with(name, state, None, Interaction::None)
}

/// [`pattern_item`] with a name being typed into it, refused or not, and `interaction` done
/// to it.
fn pattern_item_with(
    name: &'static str,
    state: PatternItemState,
    renaming: Option<(&str, bool)>,
    interaction: Interaction,
) -> Story {
    Story {
        name,
        component: "PatternItem",
        focus: None,
        input: StoryInput::PatternItem {
            state,
            renaming: renaming.map(|(text, invalid)| (text.to_owned(), invalid)),
            interaction,
        },
    }
}

/// A Song Entry that is neither selected nor playing.
fn chorus_entry() -> SongEntryState {
    SongEntryState {
        number: 2,
        name: "Chorus".to_owned(),
        pattern: 2,
        repeats: 2,
        selected: false,
        playing: false,
    }
}

fn song_entry(name: &'static str, state: SongEntryState, interaction: Interaction) -> Story {
    Story {
        name,
        component: "SongEntryBlock",
        focus: None,
        input: StoryInput::SongEntry { state, interaction },
    }
}

fn segmented(name: &'static str, choices: Vec<Choice<String>>, value: &str) -> Story {
    Story {
        name,
        component: "Segmented",
        focus: None,
        input: StoryInput::Segmented {
            choices,
            value: value.to_owned(),
            interaction: Interaction::None,
        },
    }
}

/// The buffer sizes of the Settings window, numbers in B612 Mono.
fn buffer_sizes() -> Vec<Choice<String>> {
    ["64", "128", "256", "512"]
        .into_iter()
        .map(|frames| Choice::number(frames.to_owned(), frames))
        .collect()
}

/// A Select of output devices, the second one chosen; the third can't be chosen.
fn select(name: &'static str, open: bool) -> Story {
    select_with(name, open, true, Interaction::None)
}

/// [`select`], `enabled` or not, with `interaction` done to its field.
fn select_with(name: &'static str, open: bool, enabled: bool, interaction: Interaction) -> Story {
    let device = |name: &str| Choice::new(name.to_owned(), name);
    Story {
        name,
        component: "Select",
        focus: None,
        input: StoryInput::Select {
            choices: vec![
                device("MacBook Pro Speakers"),
                device("Studio Display Speakers"),
                device("USB Audio Interface").enabled(false),
            ],
            value: "Studio Display Speakers".to_owned(),
            open,
            enabled,
            interaction,
        },
    }
}

impl Story {
    /// What the snapshot test does before the picture, and the accessible name of the
    /// widget it does it to; `None` for a widget at rest.
    #[must_use]
    pub fn interaction(&self) -> Option<(Interaction, String)> {
        if let Some(target) = self.focus {
            return Some((Interaction::Focus, target.to_owned()));
        }
        let (interaction, target) = match &self.input {
            StoryInput::Button(story) => (story.interaction, story.label.clone()),
            StoryInput::Segmented {
                choices,
                value,
                interaction,
            } => {
                let on = choices.iter().find(|choice| choice.value == *value)?;
                (*interaction, on.label.clone())
            }
            StoryInput::Select { interaction, .. } => (*interaction, self.name.to_owned()),
            StoryInput::Tempo { interaction, .. } => (*interaction, "Tempo".to_owned()),
            StoryInput::Grid { interaction, .. } => (*interaction, "Grid".to_owned()),
            StoryInput::PatternItem {
                state, interaction, ..
            } => {
                let PatternItemState {
                    number,
                    name,
                    details,
                    ..
                } = state;
                let target = format!("Pattern {number:02}, {name}, {details}");
                (*interaction, target)
            }
            StoryInput::SongEntry { state, interaction } => {
                let SongEntryState {
                    number,
                    name,
                    pattern,
                    repeats,
                    ..
                } = state;
                let target = format!("Song Entry {number:02}, {name}, P{pattern:02}, ×{repeats}");
                (*interaction, target)
            }
            _ => return None,
        };
        (interaction != Interaction::None).then_some((interaction, target))
    }

    /// The room the story is drawn in.
    #[must_use]
    pub fn size(&self) -> egui::Vec2 {
        match &self.input {
            StoryInput::Pad(_, PadSize::Large) => LARGE_STORY_SIZE,
            StoryInput::Pad(_, PadSize::Compact) | StoryInput::KeyCap(_) => STORY_SIZE,
            StoryInput::Segmented { .. } | StoryInput::Select { .. } => CHOICE_STORY_SIZE,
            StoryInput::SourceItem(_) => source_item_story_size(),
            StoryInput::PatternItem { .. } => pattern_item_story_size(),
            StoryInput::SongEntry { .. } => song_entry_story_size(),
            StoryInput::Button(_) => BUTTON_STORY_SIZE,
            StoryInput::Overview(_) => {
                egui::vec2(WAVE_STORY_WIDTH, tokens().component.overview_h + 32.0)
            }
            StoryInput::Zoom(_) => egui::vec2(WAVE_STORY_WIDTH, tokens().component.zoom_h + 52.0),
            StoryInput::ChopStrip(_) => {
                egui::vec2(WAVE_STORY_WIDTH, tokens().component.chop_strip_h + 32.0)
            }
            StoryInput::Fader { .. } => FADER_STORY_SIZE,
            StoryInput::Readout { .. }
            | StoryInput::Position { .. }
            | StoryInput::Tempo { .. }
            | StoryInput::LedToggle { .. }
            | StoryInput::BankMarker(_) => CONTROL_STORY_SIZE,
            StoryInput::Grid { state, .. } => {
                let component = &tokens().component;
                let rows = state.rows.len() as f32;
                // The ruler, the scroll bar and the padding.
                let around = 66.0;
                let lane = match state.lane {
                    Some(_) => component.velocity_lane_h + tokens().space.s2,
                    None => 0.0,
                };
                let height = lane + rows * (component.grid_row_h + component.grid_row_gap) + around;
                egui::vec2(WAVE_STORY_WIDTH, height)
            }
            StoryInput::KeyLegend(_) => KEY_LEGEND_STORY_SIZE,
            StoryInput::GestureLegend(_) => GESTURE_LEGEND_STORY_SIZE,
        }
    }

    /// Draws the story's widget on the Shell of the active Kit.
    pub fn show(&self, ui: &mut egui::Ui) {
        let kit = active_kit(ui.ctx());
        let padding = tokens().space.s4;
        // The whole canvas is the Shell, not only the frame around the widget.
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, kit.colors.ground);
        egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(padding)
            .show(ui, |ui| match &self.input {
                StoryInput::Pad(state, size) => {
                    ui.add(Pad::new(state).size(*size));
                }
                StoryInput::KeyCap(key) => {
                    ui.add(KeyCap::new(key));
                }
                StoryInput::KeyLegend(keys) => {
                    let keys: Vec<(&str, &str)> = keys
                        .iter()
                        .map(|(cap, action)| (cap.as_str(), action.as_str()))
                        .collect();
                    ui.add(KeyLegend::new(&keys));
                }
                StoryInput::Segmented { choices, value, .. } => {
                    let mut value = value.clone();
                    ui.add(Segmented::new(self.name, &mut value, choices));
                }
                StoryInput::BankMarker(label) => {
                    ui.add(BankMarker::new(label));
                }
                StoryInput::GestureLegend(gestures) => {
                    let gestures: Vec<(&str, &str)> = gestures
                        .iter()
                        .map(|(gesture, effect)| (gesture.as_str(), effect.as_str()))
                        .collect();
                    ui.add(GestureLegend::new(&gestures));
                }
                StoryInput::Grid { state, .. } => {
                    Grid::new(state).show(ui);
                }
                StoryInput::Select {
                    choices,
                    value,
                    open,
                    enabled,
                    ..
                } => {
                    let mut value = value.clone();
                    let select = Select::new(self.name, &mut value, choices);
                    let response = ui.add_enabled(*enabled, select);
                    if *open {
                        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&response));
                    }
                }
                StoryInput::SourceItem(state) => {
                    ui.add(SourceItem::new(state));
                }
                StoryInput::PatternItem {
                    state, renaming, ..
                } => {
                    let id = ui.unique_id().with("pattern item");
                    PatternItem::new(id, state).show(ui);
                    match renaming {
                        Some((text, true)) => {
                            PatternItem::begin_invalid_rename(ui.ctx(), id, text);
                        }
                        Some((text, false)) => {
                            PatternItem::begin_rename(ui.ctx(), id, text, false);
                        }
                        None => {}
                    }
                }
                StoryInput::SongEntry { state, .. } => {
                    let id = ui.unique_id().with("song entry");
                    ui.add(SongEntryBlock::new(id, state));
                }
                StoryInput::Button(story) => {
                    ui.add(story.button());
                }
                StoryInput::Overview(state) => {
                    Overview::new(state, Some(&StorySource)).show(ui);
                }
                StoryInput::Zoom(state) => {
                    Zoom::new(state, Some(&StorySource)).show(ui);
                }
                StoryInput::ChopStrip(entries) => {
                    ChopStrip::new(entries, Some(&StorySource), "No Chops of this Source").show(ui);
                }
                StoryInput::Fader {
                    setting,
                    value,
                    focused,
                } => {
                    let mut value = *value;
                    let response = ui.add(setting.fader(&mut value, &kit));
                    if *focused {
                        response.request_focus();
                    }
                }
                StoryInput::Position { text, live } => {
                    ui.add(Readout::new("Position", text).live(*live));
                }
                StoryInput::Tempo { bpm, .. } => {
                    let mut bpm = *bpm;
                    let tempo = Readout::editable("Tempo", &mut bpm, Unit::Bpm, 40.0..=250.0);
                    ui.add(tempo.adjustable(120.0, 1.0));
                }
                StoryInput::Readout { value, typing } => {
                    let mut value = *value;
                    let readout =
                        Readout::editable("CUTOFF", &mut value, Unit::Hertz, 20.0..=20_000.0);
                    let response = ui.add(readout);
                    if let Some((text, invalid)) = typing {
                        Readout::begin_typing(ui.ctx(), response.id, text, *invalid);
                    }
                }
                StoryInput::LedToggle {
                    label,
                    on,
                    enabled,
                    focused,
                    shortcut,
                } => {
                    let mut on = *on;
                    let mut toggle = LedToggle::new(&mut on, label).enabled(*enabled);
                    if let Some(key) = shortcut {
                        toggle = toggle.shortcut(key);
                    }
                    let response = ui.add(toggle);
                    if *focused {
                        response.request_focus();
                    }
                }
            });
    }

    /// Controls that edit the story's inputs.
    pub fn edit(&mut self, ui: &mut egui::Ui) {
        match &mut self.input {
            StoryInput::Pad(state, size) => edit_pad(ui, state, size),
            StoryInput::KeyCap(key) => {
                ui.label("Key");
                ui.text_edit_singleline(key);
            }
            StoryInput::KeyLegend(keys) | StoryInput::GestureLegend(keys) => {
                for (cap, action) in keys {
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(cap);
                        ui.text_edit_singleline(action);
                    });
                }
            }
            StoryInput::Segmented { choices, value, .. } => edit_choices(ui, choices, value),
            StoryInput::BankMarker(label) => {
                ui.label("Label");
                ui.text_edit_singleline(label);
            }
            StoryInput::Grid { state, .. } => edit_grid(ui, state),
            StoryInput::Select {
                choices,
                value,
                open,
                enabled,
                ..
            } => {
                edit_choices(ui, choices, value);
                ui.checkbox(open, "Open");
                ui.checkbox(enabled, "Enabled");
            }
            StoryInput::SourceItem(state) => {
                ui.label("Name");
                ui.text_edit_singleline(&mut state.name);
                ui.label("Details");
                ui.text_edit_singleline(&mut state.details);
                ui.checkbox(&mut state.shown, "Shown");
                ui.checkbox(&mut state.missing, "Missing");
            }
            StoryInput::PatternItem {
                state, renaming, ..
            } => {
                ui.add(egui::DragValue::new(&mut state.number).prefix("Number "));
                ui.label("Name");
                ui.text_edit_singleline(&mut state.name);
                ui.label("Details");
                ui.text_edit_singleline(&mut state.details);
                ui.checkbox(&mut state.current, "Current");
                ui.checkbox(&mut state.playing, "Playing");
                ui.checkbox(&mut state.next, "Next");
                edit_typing(ui, renaming);
            }
            StoryInput::SongEntry { state, .. } => {
                ui.add(egui::DragValue::new(&mut state.number).prefix("Number "));
                ui.label("Name");
                ui.text_edit_singleline(&mut state.name);
                ui.add(egui::DragValue::new(&mut state.pattern).prefix("Pattern "));
                ui.add(egui::DragValue::new(&mut state.repeats).prefix("Repeats "));
                ui.checkbox(&mut state.selected, "Selected");
                ui.checkbox(&mut state.playing, "Playing");
            }
            StoryInput::Button(story) => {
                ui.label("Label");
                ui.text_edit_singleline(&mut story.label);
                ui.checkbox(&mut story.icon_only, "Glyph only");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut story.glyph, None, "No glyph");
                    ui.radio_value(&mut story.glyph, Some(Glyph::Play), "Play");
                    ui.radio_value(&mut story.glyph, Some(Glyph::Stop), "Stop");
                    ui.radio_value(&mut story.glyph, Some(Glyph::Minus), "Minus");
                    ui.radio_value(&mut story.glyph, Some(Glyph::Plus), "Plus");
                    let arrows = [(Glyph::ArrowLeft, "Left"), (Glyph::ArrowRight, "Right")];
                    for (glyph, name) in arrows {
                        ui.radio_value(&mut story.glyph, Some(glyph), name);
                    }
                });
                ui.checkbox(&mut story.latched, "Latched");
                ui.checkbox(&mut story.danger, "Danger");
                ui.checkbox(&mut story.enabled, "Enabled");
                ui.checkbox(&mut story.live, "Live");
            }
            StoryInput::Overview(state) => {
                edit_chops(ui, &mut state.chops);
                edit_selection(ui, &mut state.selection);
                edit_playhead(ui, &mut state.playhead);
            }
            StoryInput::Zoom(state) => {
                ui.horizontal(|ui| {
                    ui.label("Shows frames");
                    let (start, end) = (&mut state.start.0, &mut state.end.0);
                    ui.add(egui::DragValue::new(start).range(0..=*end - 1));
                    ui.add(egui::DragValue::new(end).range(*start + 1..=state.length.0));
                });
                edit_chops(ui, &mut state.chops);
                edit_selection(ui, &mut state.selection);
                edit_playhead(ui, &mut state.playhead);
            }
            StoryInput::ChopStrip(entries) => {
                for entry in entries {
                    let label = format!("{} selected", entry.chop.pad);
                    ui.checkbox(&mut entry.chop.selected, label);
                }
            }
            StoryInput::Fader {
                setting,
                value,
                focused,
            } => {
                ui.label("Setting");
                ui.horizontal(|ui| {
                    ui.radio_value(setting, FaderSetting::Volume, "Volume");
                    ui.radio_value(setting, FaderSetting::Pan, "Pan");
                    ui.radio_value(setting, FaderSetting::Cents, "Fine");
                    ui.radio_value(setting, FaderSetting::Cutoff, "Cutoff");
                });
                ui.add(egui::DragValue::new(value).prefix("Value "));
                ui.checkbox(focused, "Focused");
            }
            StoryInput::Position { text, live } => {
                ui.label("Text");
                ui.text_edit_singleline(text);
                ui.checkbox(live, "Live");
            }
            StoryInput::Tempo { bpm, .. } => {
                ui.add(egui::DragValue::new(bpm).prefix("Value (BPM) "));
            }
            StoryInput::Readout { value, typing } => {
                ui.add(egui::DragValue::new(value).prefix("Value (Hz) "));
                edit_typing(ui, typing);
            }
            StoryInput::LedToggle {
                label,
                on,
                enabled,
                focused,
                ..
            } => {
                ui.label("Label");
                ui.text_edit_singleline(label);
                ui.checkbox(on, "On");
                ui.checkbox(enabled, "Enabled");
                ui.checkbox(focused, "Focused");
            }
        }
    }
}

fn edit_grid(ui: &mut egui::Ui, state: &mut GridState) {
    ui.add(egui::Slider::new(&mut state.steps.step.0, 80..=960).text("Step (ticks)"));
    let mut playing = state.playhead.is_some();
    ui.checkbox(&mut playing, "Playing");
    let mut tick = state.playhead.unwrap_or_default().0;
    ui.add(egui::Slider::new(&mut tick, 0..=state.steps.length.0 - 1).text("Playhead"));
    state.playhead = playing.then_some(GridTick(tick));
    for row in &mut state.rows {
        ui.horizontal(|ui| {
            ui.label(&row.pad);
            ui.checkbox(&mut row.selected, "Selected");
            ui.checkbox(&mut row.filled, "Chop");
        });
    }
    for hit in &mut state.hits {
        ui.horizontal(|ui| {
            ui.label(format!("Hit {}", state.rows[hit.row].pad));
            ui.add(egui::DragValue::new(&mut hit.tick.0).prefix("Tick "));
            ui.add(egui::Slider::new(&mut hit.velocity, 1..=127).text("Velocity"));
        });
    }
    for hit in state.lane.iter_mut().flat_map(|lane| &mut lane.hits) {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut hit.tick.0).prefix("Lane tick "));
            ui.add(egui::Slider::new(&mut hit.velocity, 1..=127).text("Velocity"));
        });
    }
}

/// Controls for a text being typed, and whether Return refused it.
fn edit_typing(ui: &mut egui::Ui, typing: &mut Option<(String, bool)>) {
    let mut is_typing = typing.is_some();
    ui.checkbox(&mut is_typing, "Typing");
    match (is_typing, typing.as_mut()) {
        (true, Some((text, invalid))) => {
            ui.text_edit_singleline(text);
            ui.checkbox(invalid, "Invalid");
        }
        (true, None) => *typing = Some((String::new(), false)),
        (false, _) => *typing = None,
    }
}

fn edit_chops(ui: &mut egui::Ui, chops: &mut [ChopMark]) {
    for chop in chops {
        let label = format!("{} selected", chop.pad);
        ui.checkbox(&mut chop.selected, label);
    }
}

fn edit_playhead(ui: &mut egui::Ui, playhead: &mut Option<WaveFrame>) {
    let mut frame = playhead.unwrap_or_default().0;
    ui.add(egui::Slider::new(&mut frame, 0..=StorySource.length().0).text("Playhead"));
    *playhead = Some(WaveFrame(frame));
}

fn edit_selection(ui: &mut egui::Ui, selection: &mut Option<[WaveFrame; 2]>) {
    let mut selected = selection.is_some();
    ui.checkbox(&mut selected, "Range selected");
    let [mut start, mut end] = selection.unwrap_or_else(story_range).map(|frame| frame.0);
    let length = StorySource.length().0;
    ui.add(egui::Slider::new(&mut start, 0..=length).text("Range start"));
    ui.add(egui::Slider::new(&mut end, 0..=length).text("Range end"));
    let [start, end] = [WaveFrame(start), WaveFrame(end)];
    *selection = selected.then_some([start.min(end), start.max(end)]);
}

fn edit_choices(ui: &mut egui::Ui, choices: &mut [Choice<String>], value: &mut String) {
    ui.label("On / enabled");
    for choice in choices {
        ui.horizontal(|ui| {
            ui.radio_value(value, choice.value.clone(), "");
            ui.checkbox(&mut choice.enabled, "");
            ui.text_edit_singleline(&mut choice.label);
        });
    }
}

fn edit_pad(ui: &mut egui::Ui, state: &mut PadState, size: &mut PadSize) {
    ui.label("Size");
    ui.horizontal(|ui| {
        ui.radio_value(size, PadSize::Compact, "Compact");
        ui.radio_value(size, PadSize::Large, "Large");
    });
    ui.label("Name");
    ui.text_edit_singleline(&mut state.name);
    ui.label("Key");
    ui.text_edit_singleline(&mut state.key);
    let mut number = state.position.number();
    ui.add(egui::Slider::new(&mut number, 1..=16).text("Position"));
    if let Some(position) = PadPosition::new(number) {
        state.position = position;
    }
    let mut has_chop = state.chop.is_some();
    ui.checkbox(&mut has_chop, "Chop");
    match (has_chop, &mut state.chop) {
        (true, Some(chop)) => {
            ui.text_edit_singleline(chop);
            ui.label("Modes");
            ui.text_edit_singleline(&mut state.modes);
        }
        (true, None) => {
            state.chop = Some(String::new());
            state.waveform = story_waveform();
        }
        (false, _) => {
            state.chop = None;
            state.waveform = Arc::new([]);
        }
    }
    ui.checkbox(&mut state.selected, "Selected");
    ui.checkbox(&mut state.sounding, "Sounding");
    ui.checkbox(&mut state.source_missing, "Source missing");
    ui.label("Drop target");
    ui.horizontal(|ui| {
        ui.radio_value(&mut state.drop, None, "None");
        ui.radio_value(&mut state.drop, Some(PadDrop::Move), "Move");
        ui.radio_value(&mut state.drop, Some(PadDrop::Swap), "Swap");
    });
}
