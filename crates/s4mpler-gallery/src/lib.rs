//! The component gallery (ADR-0012): every widget of `s4mpler-ui` in each state its
//! guideline in `design/components/` lists. Each story is also a seam-5 image snapshot
//! (ADR-0010).

use eframe::egui;
use s4mpler_ui::{
    KeyCap, Pad, PadDrop, PadPosition, PadState, SOURCE_LIST_WIDTH, SourceItem, SourceItemState,
    active_kit, tokens,
};

/// Room a story is drawn in: one compact Pad of the Chop View's 4 × 4 grid, plus padding.
/// A gallery canvas, not a design value.
pub const STORY_SIZE: egui::Vec2 = egui::vec2(132.0, 96.0);

/// Room a SourceItem story is drawn in: the Sources list's width, one row high, plus
/// padding. A gallery canvas, not a design value.
pub const SOURCE_ITEM_STORY_SIZE: egui::Vec2 = egui::vec2(SOURCE_LIST_WIDTH, 88.0);

/// One widget in one state.
#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    /// Unique name, also the snapshot's file name: `<component>_<state>`.
    pub name: &'static str,
    /// The component's guideline, `design/components/<component>.md`.
    pub component: &'static str,
    /// The widget's inputs, editable in the gallery.
    pub input: StoryInput,
}

/// The inputs of a story's widget.
#[derive(Clone, Debug, PartialEq)]
pub enum StoryInput {
    /// A Pad.
    Pad(PadState),
    /// A KeyCap and its key.
    KeyCap(String),
    /// A row of the Sources list.
    SourceItem(SourceItemState),
}

/// Every story, in gallery order.
#[must_use]
pub fn stories() -> Vec<Story> {
    let position = |number| PadPosition::new(number).expect("story Pads are positions 1 to 16");
    let filled = |name: &str, key: &str, number| PadState {
        chop: Some("3.17 s".to_owned()),
        ..PadState::empty(name, key, position(number))
    };
    let pad = |name, state| Story {
        name,
        component: "Pad",
        input: StoryInput::Pad(state),
    };
    vec![
        pad("pad_empty", PadState::empty("B5", "Q", position(5))),
        pad("pad_filled", filled("A5", "Q", 5)),
        pad(
            "pad_selected",
            PadState {
                selected: true,
                ..filled("A4", "4", 4)
            },
        ),
        pad(
            "pad_sounding",
            PadState {
                sounding: true,
                ..filled("A2", "2", 2)
            },
        ),
        pad(
            "pad_drop_move",
            PadState {
                drop: Some(PadDrop::Move),
                ..PadState::empty("A11", "D", position(11))
            },
        ),
        pad(
            "pad_drop_swap",
            PadState {
                drop: Some(PadDrop::Swap),
                ..filled("A7", "E", 7)
            },
        ),
        pad(
            "pad_source_missing",
            PadState {
                source_missing: true,
                ..filled("A9", "A", 9)
            },
        ),
        Story {
            name: "keycap",
            component: "KeyCap",
            input: StoryInput::KeyCap("Q".to_owned()),
        },
        source_item(
            "source_item_shown",
            SourceItemState {
                shown: true,
                ..source(
                    "Strings and keys.aiff",
                    "3:18.000 · 44.1 kHz · stereo · 6 Chops",
                )
            },
        ),
        source_item(
            "source_item_other",
            source("Drum take 07.flac", "1:05.000 · 48 kHz · stereo · 3 Chops"),
        ),
        source_item(
            "source_item_missing",
            SourceItemState {
                missing: true,
                ..source("Street ambience.wav", "Missing from sources/")
            },
        ),
    ]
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
        input: StoryInput::SourceItem(state),
    }
}

impl Story {
    /// The room the story is drawn in.
    #[must_use]
    pub fn size(&self) -> egui::Vec2 {
        match self.input {
            StoryInput::SourceItem(_) => SOURCE_ITEM_STORY_SIZE,
            StoryInput::Pad(_) | StoryInput::KeyCap(_) => STORY_SIZE,
        }
    }

    /// Draws the story's widget on the Shell of the active Kit.
    pub fn show(&self, ui: &mut egui::Ui) {
        let kit = active_kit(ui.ctx());
        let padding = tokens().space.s4;
        egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(padding)
            .show(ui, |ui| match &self.input {
                StoryInput::Pad(state) => {
                    ui.add(Pad::new(state));
                }
                StoryInput::KeyCap(key) => {
                    ui.add(KeyCap::new(key));
                }
                StoryInput::SourceItem(state) => {
                    ui.add(SourceItem::new(state));
                }
            });
    }

    /// Controls that edit the story's inputs.
    pub fn edit(&mut self, ui: &mut egui::Ui) {
        match &mut self.input {
            StoryInput::Pad(state) => edit_pad(ui, state),
            StoryInput::KeyCap(key) => {
                ui.label("Key");
                ui.text_edit_singleline(key);
            }
            StoryInput::SourceItem(state) => {
                ui.label("Name");
                ui.text_edit_singleline(&mut state.name);
                ui.label("Details");
                ui.text_edit_singleline(&mut state.details);
                ui.checkbox(&mut state.shown, "Shown");
                ui.checkbox(&mut state.missing, "Missing");
            }
        }
    }
}

fn edit_pad(ui: &mut egui::Ui, state: &mut PadState) {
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
        }
        (true, None) => state.chop = Some(String::new()),
        (false, _) => state.chop = None,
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
