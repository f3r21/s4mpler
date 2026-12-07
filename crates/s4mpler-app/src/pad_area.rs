//! The Pad area of the Play View and the Chop View: the 16 Pads of the shown Bank, the
//! Pad keys that play them and the arrow keys that switch Bank.

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{self, Key, Rect, vec2};
use s4mpler_engine::{Pads, StereoBuffer};
use s4mpler_project::{Bank, PadId, PadSettings, Project, TriggerMode, VoiceMode};
use s4mpler_ui::{KeyCap, Pad, PadPosition, PadSize, PadState, active_kit, tokens};

use crate::audio::PadCommand;
use crate::engine_pad;

/// The Pad keys in Pad order, matched by physical position, with the US QWERTY label
/// their KeyCaps show.
const PAD_KEYS: [(Key, &str); 16] = [
    (Key::Num1, "1"),
    (Key::Num2, "2"),
    (Key::Num3, "3"),
    (Key::Num4, "4"),
    (Key::Q, "Q"),
    (Key::W, "W"),
    (Key::E, "E"),
    (Key::R, "R"),
    (Key::A, "A"),
    (Key::S, "S"),
    (Key::D, "D"),
    (Key::F, "F"),
    (Key::Z, "Z"),
    (Key::X, "X"),
    (Key::C, "C"),
    (Key::V, "V"),
];

/// Pads per row of the grid.
const GRID_COLUMNS: usize = 4;

/// Columns of a Pad's waveform: more than a large Pad is wide in points.
const WAVEFORM_COLUMNS: usize = 256;

/// What a Pad shows of its Chop.
#[derive(Clone, Default)]
struct ChopView {
    /// The Chop's length, `250 ms` or `3.17 s`; `None` when the Pad has no Chop.
    length: Option<String>,
    waveform: Arc<[[f32; 2]]>,
}

impl ChopView {
    /// What a Pad shows of `chop`, or of no Chop.
    fn of(chop: Option<&StereoBuffer>) -> Self {
        chop.map(|chop| Self {
            length: Some(length(chop)),
            waveform: waveform(chop),
        })
        .unwrap_or_default()
    }
}

/// The Pad area's state: what each Pad's Chop looks like, the shown Bank, the selected
/// Pad and which Pads the keys and the pointer hold.
pub(crate) struct PadArea {
    chops: BTreeMap<PadId, ChopView>,
    bank: Bank,
    selected: PadId,
    /// The Pad each Pad key started, released on key-up even after a Bank switch.
    held_keys: [Option<PadId>; 16],
    /// The Pad the pointer pressed, released when the pointer button goes up.
    held_click: Option<PadId>,
}

impl PadArea {
    /// The Pad area of `project`, whose Pads play `pads`, showing Bank A with Pad A1
    /// selected.
    pub(crate) fn new(pads: &Pads) -> Self {
        let chops = PadId::all()
            .map(|id| (id, ChopView::of(pads[engine_pad(id)].chop.as_ref())))
            .collect();
        Self {
            chops,
            bank: Bank::A,
            selected: pad_of(Bank::A, 0),
            held_keys: [None; 16],
            held_click: None,
        }
    }

    /// Shows `chop` as the Chop of `pad`, after the Pad's Chop changed; `None` shows the
    /// Pad empty.
    pub(crate) fn set_chop(&mut self, pad: PadId, chop: Option<&StereoBuffer>) {
        self.chops.insert(pad, ChopView::of(chop));
    }

    /// The shown Bank, whose Pads the Pad keys play.
    pub(crate) fn bank(&self) -> Bank {
        self.bank
    }

    /// The selected Pad, whose Pad Settings the Play View shows.
    pub(crate) fn selected(&self) -> PadId {
        self.selected
    }

    /// Selects `pad` and shows its Bank.
    pub(crate) fn select(&mut self, pad: PadId) {
        self.selected = pad;
        self.bank = pad.bank();
    }

    /// The length of the Chop on `pad`, as its Pad shows it; `None` without a Chop.
    pub(crate) fn chop_length(&self, pad: PadId) -> Option<&str> {
        self.chops[&pad].length.as_deref()
    }

    /// Applies this frame's key events in order: ← and → switch Bank without wrapping,
    /// when `bank_keys`; a Pad key plays its Pad of the shown Bank, stops it with ⇧, and
    /// releases the Pad it started when it goes up. Keys pressed with ⌘ or ⌃ are
    /// shortcuts, not Pad keys. Returns what the engine has to do.
    pub(crate) fn handle_keys(
        &mut self,
        input: &egui::InputState,
        bank_keys: bool,
    ) -> Vec<PadCommand> {
        let mut commands = Vec::new();
        for event in &input.events {
            let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat: false,
                modifiers,
            } = event
            else {
                continue;
            };
            let key = physical_key.unwrap_or(*key);
            match key {
                Key::ArrowLeft if *pressed && bank_keys => self.bank = step_bank(self.bank, -1),
                Key::ArrowRight if *pressed && bank_keys => self.bank = step_bank(self.bank, 1),
                _ => {}
            }
            if *pressed && (modifiers.command || modifiers.ctrl) {
                continue;
            }
            let Some(index) = PAD_KEYS.iter().position(|(pad_key, _)| *pad_key == key) else {
                continue;
            };
            let pad = pad_of(self.bank, index);
            match (*pressed, modifiers.shift) {
                (true, true) => commands.push(PadCommand::Stop(engine_pad(pad))),
                (true, false) => {
                    commands.push(PadCommand::Press(engine_pad(pad)));
                    self.held_keys[index] = Some(pad);
                }
                (false, _) => {
                    if let Some(held) = self.held_keys[index].take() {
                        commands.push(PadCommand::Release(engine_pad(held)));
                    }
                }
            }
        }
        commands
    }

    /// Draws the Bank, the 4 × 4 grid of the shown Bank's Pads in `size` and the key
    /// legend. A Pad pressed with the pointer is selected and plays until the button goes
    /// up. Returns what the engine has to do.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        size: PadSize,
    ) -> Vec<PadCommand> {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let mut commands = Vec::new();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.label(tokens.text.label.job("BANK", kit.colors.text_4));
            ui.label(tokens.text.value.job(bank_name(self.bank), kit.colors.text));
            ui.add(KeyCap::new("←"));
            ui.add(KeyCap::new("→"));
        });
        ui.add_space(tokens.space.s2);

        let gap = tokens.space.s2;
        let width = (ui.available_width() - gap * (GRID_COLUMNS - 1) as f32) / GRID_COLUMNS as f32;
        let height = Pad::height(size);
        let origin = ui.cursor().min;
        let pointer_pressed = ui.input(|input| input.pointer.primary_pressed());
        let selected_before = self.selected;
        for (index, (_, key)) in PAD_KEYS.iter().enumerate() {
            let id = pad_of(self.bank, index);
            let chop = &self.chops[&id];
            let state = PadState {
                chop: chop
                    .length
                    .as_deref()
                    .map(|length| summary(length, &project.pad(id).settings)),
                waveform: Arc::clone(&chop.waveform),
                selected: id == self.selected,
                ..PadState::empty(&pad_name(id), key, position(index))
            };
            let (row, column) = (index / GRID_COLUMNS, index % GRID_COLUMNS);
            let rect = Rect::from_min_size(
                origin + vec2(column as f32 * (width + gap), row as f32 * (height + gap)),
                vec2(width, height),
            );
            let response = ui.put(rect, Pad::new(&state).size(size));
            if pointer_pressed && response.contains_pointer() {
                self.selected = id;
                commands.push(PadCommand::Press(engine_pad(id)));
                self.held_click = Some(id);
            } else if response.clicked() && self.held_click.is_none() {
                // A click without a pointer press, from the accessibility tree.
                self.selected = id;
                commands.push(PadCommand::Press(engine_pad(id)));
                commands.push(PadCommand::Release(engine_pad(id)));
            }
        }
        if self.selected != selected_before {
            // The Pads above were drawn with the old selection.
            ui.ctx().request_repaint();
        }
        if ui.input(|input| input.pointer.primary_released())
            && let Some(held) = self.held_click.take()
        {
            commands.push(PadCommand::Release(engine_pad(held)));
        }
        if size == PadSize::Compact {
            // The Chop View has no room for the key legend (`chop-view.png`).
            return commands;
        }
        ui.add_space(tokens.space.s3);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.add(KeyCap::new("1–V"));
            ui.label(tokens.text.label.job("PLAY", kit.colors.text_4));
            ui.add_space(tokens.space.s4);
            ui.add(KeyCap::new("⇧ + key"));
            ui.label(tokens.text.label.job("STOP PAD", kit.colors.text_4));
        });
        commands
    }
}

/// Pad `index` (0 to 15) of `bank`.
fn pad_of(bank: Bank, index: usize) -> PadId {
    let number = u8::try_from(index + 1).expect("a Pad index is 0 to 15");
    PadId::new(bank, number).expect("a Pad index is 0 to 15")
}

/// The Pad position of Pad `index` (0 to 15), which picks its colour in every Bank.
pub(crate) fn position(index: usize) -> PadPosition {
    let number = u8::try_from(index + 1).expect("a Pad index is 0 to 15");
    PadPosition::new(number).expect("a Pad index is 0 to 15")
}

/// The Bank `step` Banks after `bank`, held at A and D.
fn step_bank(bank: Bank, step: isize) -> Bank {
    let index = Bank::ALL.iter().position(|b| *b == bank).unwrap_or(0);
    let last = Bank::ALL.len() - 1;
    Bank::ALL[index.saturating_add_signed(step).min(last)]
}

fn bank_name(bank: Bank) -> &'static str {
    match bank {
        Bank::A => "A",
        Bank::B => "B",
        Bank::C => "C",
        Bank::D => "D",
    }
}

/// The Pad's name, `A1` … `D16`.
pub(crate) fn pad_name(id: PadId) -> String {
    format!("{}{}", bank_name(id.bank()), id.number())
}

/// A Chop's length as Pads and the Chop Strip show it: `ms` under 1 s, then `s`.
pub(crate) fn format_length(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{:.0} ms", seconds * 1000.0)
    } else {
        format!("{seconds:.2} s")
    }
}

/// The label of the Pad key that plays `id` in its Bank, e.g. `Q`.
pub(crate) fn key_label(id: PadId) -> &'static str {
    PAD_KEYS[usize::from(id.number() - 1)].1
}

/// The Pad position of `id`, which picks its colour.
pub(crate) fn pad_position(id: PadId) -> PadPosition {
    position(usize::from(id.number() - 1))
}

/// The Chop's length as a Pad shows it: `ms` under 1 s, then `s`.
fn length(chop: &StereoBuffer) -> String {
    format_length(chop.frames().len() as f64 / f64::from(chop.sample_rate().hz()))
}

/// The Chop's `length` and the modes that differ from the defaults, as a Pad shows
/// them: `3.56 s Gate · Loop`, `420 ms Rev · Choke 1`.
fn summary(length: &str, settings: &PadSettings) -> String {
    let mut text = length.to_owned();
    let choke = settings.choke_group.get();
    let modes: Vec<String> = [
        (settings.trigger_mode == TriggerMode::Gate).then(|| "Gate".to_owned()),
        (settings.voice_mode == VoiceMode::Poly).then(|| "Poly".to_owned()),
        settings.looping.then(|| "Loop".to_owned()),
        settings.reverse.then(|| "Rev".to_owned()),
        (choke > 0).then(|| format!("Choke {choke}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !modes.is_empty() {
        text.push(' ');
        text.push_str(&modes.join(" · "));
    }
    text
}

/// The lowest and highest sample of each of up to [`WAVEFORM_COLUMNS`] equal stretches
/// of `chop`, both channels together.
fn waveform(chop: &StereoBuffer) -> Arc<[[f32; 2]]> {
    let frames = chop.frames();
    let columns = WAVEFORM_COLUMNS.min(frames.len());
    (0..columns)
        .map(|column| {
            let stretch =
                &frames[column * frames.len() / columns..(column + 1) * frames.len() / columns];
            stretch
                .iter()
                .fold([f32::MAX, f32::MIN], |[low, high], &[left, right]| {
                    [low.min(left).min(right), high.max(left).max(right)]
                })
        })
        .collect()
}
