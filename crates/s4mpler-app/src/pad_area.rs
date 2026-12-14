//! The Pad area of the Play View and the Chop View: the 16 Pads of the shown Bank, the
//! Pad keys that play them and the arrow keys that switch Bank.

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{self, Key, Rect, vec2};
use s4mpler_media::{PeakPyramid, SourceAudio};
use s4mpler_project::{Bank, Chop, PadId, PadSettings, Project, TriggerMode, VoiceMode};
use s4mpler_ui::{
    BankMarker, Choice, KeyCap, Pad, PadDrop, PadPosition, PadSize, PadState, Segmented,
    active_kit, tokens,
};

use crate::audio::PadCommand;
use crate::engine_mapping::engine_pad;
use crate::panels::at_right;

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
pub(crate) struct ChopLook {
    /// The Chop's length in seconds.
    pub seconds: f64,
    /// The lowest and highest sample of each column of the Chop; none until its
    /// Source's peaks are built.
    pub waveform: Arc<[[f32; 2]]>,
    /// The Chop's Source is missing, so the Chop can't play.
    pub source_missing: bool,
}

/// What a Pad shows of its Chop, as text.
#[derive(Clone, Default)]
struct ChopView {
    /// The Chop's length, `250 ms` or `3.17 s`; `None` when the Pad has no Chop.
    length: Option<String>,
    waveform: Arc<[[f32; 2]]>,
    source_missing: bool,
}

impl ChopView {
    /// What a Pad shows of `chop`, or of no Chop.
    fn of(chop: Option<ChopLook>) -> Self {
        chop.map(|chop| Self {
            length: Some(format_seconds(chop.seconds, 0, 2)),
            waveform: chop.waveform,
            source_missing: chop.source_missing,
        })
        .unwrap_or_default()
    }
}

/// What the user did in the Pad area this frame.
#[derive(Default)]
pub(crate) struct PadAreaInput {
    /// What the engine has to do for the Pads.
    pub commands: Vec<PadCommand>,
    /// A Pad holding a Chop was dropped on another Pad: the first onto the second.
    pub moved: Option<(PadId, PadId)>,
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
    /// The Pad area with every Pad empty, showing Bank A with Pad A1 selected; give the
    /// Pads their Chops with [`PadArea::set_chop`].
    pub(crate) fn new() -> Self {
        let chops = PadId::all().map(|id| (id, ChopView::default())).collect();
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
    pub(crate) fn set_chop(&mut self, pad: PadId, chop: Option<ChopLook>) {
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

    /// Plays `pad` from a control other than its Pad, such as Play Chop, the way a Pad
    /// plays: from the pointer press on `response` until the button goes up, or once for
    /// a click from the accessibility tree. Returns what the engine has to do.
    pub(crate) fn audition(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        pad: PadId,
    ) -> Vec<PadCommand> {
        let (pressed, released) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_released(),
            )
        });
        let id = engine_pad(pad);
        if pressed && response.contains_pointer() {
            if released {
                // Pressed and let go in one frame, after `show` looked for the release.
                return vec![PadCommand::Press(id), PadCommand::Release(id)];
            }
            self.held_click = Some(pad);
            vec![PadCommand::Press(id)]
        } else if response.clicked() && !released {
            vec![PadCommand::Press(id), PadCommand::Release(id)]
        } else {
            Vec::new()
        }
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
            if let Some(&(_, _, step)) = BANK_KEYS.iter().find(|(bank_key, ..)| *bank_key == key)
                && *pressed
                && bank_keys
            {
                self.bank = step_bank(self.bank, step);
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

    /// Draws the name of the shown Bank and the keys that switch it.
    pub(crate) fn bank_name_row(&self, ui: &mut egui::Ui) {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.label(tokens.text.label.job("BANK", kit.colors.text_4));
            ui.label(tokens.text.value.job(bank_name(self.bank), kit.colors.text));
            for (_, cap, _) in BANK_KEYS {
                ui.add(KeyCap::new(cap));
            }
        });
        ui.add_space(tokens.space.s2);
    }

    /// Draws the buttons that show each Bank, with a marker on those of `marked`, which have
    /// Hits in the current Pattern, and the keys that switch it.
    pub(crate) fn bank_buttons(&mut self, ui: &mut egui::Ui, marked: &[Bank]) {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.label(tokens.text.label.job("BANK", kit.colors.text_4));
            let banks = Bank::ALL.map(|bank| {
                let choice = Choice::new(bank, bank_name(bank));
                if marked.contains(&bank) {
                    choice.marked("Hits in Pattern")
                } else {
                    choice
                }
            });
            ui.add(Segmented::new("Bank", &mut self.bank, &banks));
            for (_, cap, _) in BANK_KEYS {
                ui.add(KeyCap::new(cap));
            }
            at_right(ui, |ui| {
                ui.add(BankMarker::new("HITS IN PATTERN"));
            });
        });
        ui.add_space(tokens.space.s2);
    }

    /// Draws the 4 × 4 grid of the shown Bank's Pads in `size`. A Pad pressed with the pointer
    /// is selected and plays until the button goes up. A Pad holding a Chop can be dragged
    /// onto another Pad, which shows what the drop will do while the pointer is over it
    /// (M1-AC-31). Returns what the user did.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        size: PadSize,
    ) -> PadAreaInput {
        let tokens = tokens();
        let mut commands = Vec::new();
        let mut moved = None;

        let gap = tokens.space.s2;
        let width = (ui.available_width() - gap * (GRID_COLUMNS - 1) as f32) / GRID_COLUMNS as f32;
        let height = Pad::height(size);
        let origin = ui.cursor().min;
        let pointer_pressed = ui.input(|input| input.pointer.primary_pressed());
        let selected_before = self.selected;
        let dragged = egui::DragAndDrop::payload::<PadId>(ui.ctx()).map(|pad| *pad);
        let pointer = ui.input(|input| input.pointer.latest_pos());
        for (index, (_, key)) in PAD_KEYS.iter().enumerate() {
            let id = pad_of(self.bank, index);
            let chop = &self.chops[&id];
            let (row, column) = (index / GRID_COLUMNS, index % GRID_COLUMNS);
            let rect = Rect::from_min_size(
                origin + vec2(column as f32 * (width + gap), row as f32 * (height + gap)),
                vec2(width, height),
            );
            let has_chop = project.pad(id).chop.is_some();
            let drop = match (dragged, pointer) {
                (Some(from), Some(pointer)) if from != id && rect.contains(pointer) => {
                    Some(if has_chop {
                        PadDrop::Swap
                    } else {
                        PadDrop::Move
                    })
                }
                _ => None,
            };
            let state = PadState {
                chop: chop.length.clone(),
                modes: modes(&project.pad(id).settings),
                waveform: Arc::clone(&chop.waveform),
                source_missing: chop.source_missing,
                selected: id == self.selected,
                drop,
                ..PadState::empty(&pad_name(id), key, position(index))
            };
            let response = ui.put(rect, Pad::new(&state).size(size));
            if has_chop {
                response.dnd_set_drag_payload(id);
            }
            if let Some(from) = response.dnd_release_payload::<PadId>()
                && *from != id
            {
                moved = Some((*from, id));
            }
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
        PadAreaInput { commands, moved }
    }
}

/// The keys that switch Bank: each key, its cap and how many Banks it steps.
pub(crate) const BANK_KEYS: [(Key, &str, isize); 2] =
    [(Key::ArrowLeft, "←", -1), (Key::ArrowRight, "→", 1)];

/// The cap that names all 16 Pad keys at once, from the first to the last: `1–V`.
pub(crate) fn pad_keys_cap() -> String {
    format!("{}–{}", PAD_KEYS[0].1, PAD_KEYS[PAD_KEYS.len() - 1].1)
}

/// Pad `index` (0 to 15) of `bank`.
pub(crate) fn pad_of(bank: Bank, index: usize) -> PadId {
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

pub(crate) fn bank_name(bank: Bank) -> &'static str {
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

/// A length of `seconds` as the views show one (`design/README.md`, Content): `ms` with
/// `ms_decimals` under 1 s, then `s` with `s_decimals`.
pub(crate) fn format_seconds(seconds: f64, ms_decimals: usize, s_decimals: usize) -> String {
    if seconds < 1.0 {
        format!("{:.ms_decimals$} ms", seconds * 1000.0)
    } else {
        format!("{seconds:.s_decimals$} s")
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

/// The modes that differ from the defaults, as a Pad shows them after its Chop's length:
/// `Gate · Loop`, `Rev · Choke 1`.
fn modes(settings: &PadSettings) -> String {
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
    modes.join(" · ")
}

/// The lowest and highest sample of each of up to [`WAVEFORM_COLUMNS`] equal stretches
/// of `chop`, both channels together, read from `peaks`, the peak pyramid of its Source
/// `audio` (the UI reads no raw samples but at sample zoom).
pub(crate) fn waveform(peaks: &PeakPyramid, audio: &SourceAudio, chop: Chop) -> Arc<[[f32; 2]]> {
    let frames = chop.end.0.saturating_sub(chop.start.0);
    let columns = WAVEFORM_COLUMNS.min(usize::try_from(frames).unwrap_or(WAVEFORM_COLUMNS));
    let mut waveform = vec![[0.0; 2]; columns];
    peaks.peaks(audio, chop.start.0 as f64, chop.end.0 as f64, &mut waveform);
    waveform.into()
}
