//! The component gallery (ADR-0012): every widget of `s4mpler-ui` in each state its
//! guideline in `design/components/` lists. Each story is also a seam-5 image snapshot
//! (ADR-0010).

use eframe::egui;
use s4mpler_ui::{KeyCap, Pad, PadDrop, PadPosition, PadState, active_kit, tokens};

/// Room a story is drawn in: one compact Pad of the Chop View's 4 × 4 grid, plus padding.
/// A gallery canvas, not a design value.
pub const STORY_SIZE: egui::Vec2 = egui::vec2(132.0, 96.0);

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
    ]
}

impl Story {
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
