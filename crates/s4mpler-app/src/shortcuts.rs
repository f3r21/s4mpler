//! The keys of each view: the window answers them, and the shortcut bar names them
//! from the same tables, so the two can't disagree.

use eframe::egui::{self, Key, KeyboardShortcut, ModifierNames, Modifiers};
use s4mpler_ui::KeyLegend;

use crate::pad_area::{BANK_KEYS, pad_keys_cap};
use crate::{App, View};

/// What a key of the Chop View does.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ChopKey {
    /// Plays or stops the shown Source.
    PlaySource,
    /// Taps a Chop boundary at the playhead.
    Tap,
    /// Makes the selected range a Chop.
    MakeChop,
}

/// The Chop View's own keys, pressed without modifiers: the key, its cap, what the
/// shortcut bar says it does, and what it does.
pub(crate) const CHOP_VIEW_KEYS: [(Key, &str, &str, ChopKey); 3] = [
    (Key::Space, "Space", "PLAY", ChopKey::PlaySource),
    (Key::T, "T", "TAP", ChopKey::Tap),
    (Key::Enter, "Return", "MAKE CHOP", ChopKey::MakeChop),
];

/// What a key of the Play View does.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PlayKey {
    /// Plays or stops the current Pattern.
    PlayPattern,
    /// Starts or stops recording. Nothing until #134.
    Overdub,
    /// Turns the Metronome on or off.
    Metronome,
}

/// The Play View's own keys, as [`CHOP_VIEW_KEYS`] lists those of the Chop View.
pub(crate) const PLAY_VIEW_KEYS: [(Key, &str, &str, PlayKey); 3] = [
    (Key::Space, "Space", "PLAY/STOP", PlayKey::PlayPattern),
    (Key::Enter, "Return", "OVERDUB", PlayKey::Overdub),
    (Key::M, "M", "METRONOME", PlayKey::Metronome),
];

/// Undo; with ⇧ as well, redo.
pub(crate) const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);

/// The keys that show each view, from either of them and while a text field has focus:
/// the key, pressed with ⌘, its cap, and the view.
pub(crate) const VIEW_KEYS: [(Key, &str, View); 2] =
    [(Key::Num1, "⌘1", View::Play), (Key::Num2, "⌘2", View::Chop)];

/// The keys the shortcut bar names in `view`, each its cap and what it does.
fn shortcuts(view: View) -> Vec<(String, &'static str)> {
    let own = match view {
        View::Chop => CHOP_VIEW_KEYS.map(|(_, cap, action, _)| (cap, action)),
        View::Play => PLAY_VIEW_KEYS.map(|(_, cap, action, _)| (cap, action)),
    };
    let mut keys: Vec<_> = own.map(|(cap, action)| (cap.to_owned(), action)).into();
    let pads = if view == View::Chop { "PADS" } else { "PLAY" };
    keys.push((pad_keys_cap(), pads));
    // A Pad key with ⇧ stops its Pad (`PadArea::handle_keys`).
    keys.push((
        format!("{} + key", ModifierNames::SYMBOLS.shift),
        "STOP PAD",
    ));
    let bank: Vec<&str> = BANK_KEYS.iter().map(|&(_, cap, _)| cap).collect();
    keys.push((bank.join(" "), "BANK"));
    keys.push((UNDO.format(&ModifierNames::SYMBOLS, true), "UNDO"));
    keys.push((VIEW_KEYS.map(|(_, cap, _)| cap).join(" "), "VIEW"));
    keys
}

impl App {
    /// The bar at the bottom of the window: the keys of the shown view on the left, the
    /// output audio plays at on the right.
    pub(crate) fn shortcut_bar(&self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let keys = shortcuts(self.view);
        let keys: Vec<(&str, &str)> = keys
            .iter()
            .map(|(cap, action)| (cap.as_str(), *action))
            .collect();
        ui.horizontal(|ui| {
            ui.add(KeyLegend::new(&keys));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let status = self.audio.status();
                ui.label(tokens.text.value_sm.job(&status, kit.colors.text_3));
            });
        });
    }
}
