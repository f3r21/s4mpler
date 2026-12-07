//! The s4mpler app: the main window, the Pad keys and the audio output.

mod audio;

use eframe::egui;
use s4mpler_ui::{Pad, PadPosition, PadState};

use s4mpler_engine::{Bank, PadId, Pads};

use audio::{AudioOutput, PadCommand};

/// The Pad that plays the test sound until Sources come (M1).
const PAD_A1: PadId = PadId::new(Bank::A, 1).expect("1 is a Pad number");

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The running app.
pub struct App {
    audio: AudioOutput,
}

impl App {
    /// Installs the look (fonts and the Instrument Kit) and starts playing on `host`'s
    /// default output device.
    pub fn new(cc: &eframe::CreationContext<'_>, host: &cpal::Host) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let mut pads = Pads::new();
        pads[PAD_A1].chop = Some(s4mpler_engine::test_sound());
        let audio = AudioOutput::open(host, &pads)?;
        Ok(Self { audio })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.log_errors();
        for command in ui.input(pad_commands) {
            self.audio.send(command);
        }
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let frame = egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(tokens.space.s4);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            // M0 placeholder (spec #1): the wordmark and Pad A1, which plays the test sound.
            // The Chop View and the Play View replace it in M1.
            ui.label(tokens.text.label_strong.job("S4MPLER", kit.colors.text));
            // One column of the 4 x 4 Pad grid.
            let column = (ui.available_width() - 3.0 * tokens.space.s2) / 4.0;
            let pad = PadState::empty("A1", "1", PadPosition::new(1).expect("1 is a Pad position"));
            ui.allocate_ui(egui::vec2(column, tokens.size.pad_h), |ui| {
                ui.add(Pad::new(&pad));
            });
        });
    }
}

/// What the key of Pad A1 asked of the engine this frame, in order: a press, a stop
/// when Shift is held, a release when the key goes up. Keys are matched by physical
/// position when the platform reports it (`docs/specs/v1-overview.md`).
fn pad_commands(input: &egui::InputState) -> Vec<PadCommand> {
    input
        .events
        .iter()
        .filter_map(|event| match event {
            egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat: false,
                modifiers,
            } if physical_key.unwrap_or(*key) == egui::Key::Num1 => Some(match pressed {
                true if modifiers.shift => PadCommand::Stop(PAD_A1),
                true => PadCommand::Press(PAD_A1),
                false => PadCommand::Release(PAD_A1),
            }),
            _ => None,
        })
        .collect()
}
