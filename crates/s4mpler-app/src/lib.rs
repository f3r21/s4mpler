//! The s4mpler app: the main window, the Pad keys and the audio output.

mod audio;
mod fonts;

use eframe::egui;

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
    /// Loads the fonts and starts playing on `host`'s default output device.
    pub fn new(cc: &eframe::CreationContext<'_>, host: &cpal::Host) -> anyhow::Result<Self> {
        fonts::install(&cc.egui_ctx);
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
        egui::CentralPanel::default().show(ui, |ui| {
            // M0 placeholder (spec #1): the app name and one Pad shape, in egui's own style.
            // The designed window, through s4mpler-ui and the Kit, comes in M1.
            ui.label("S4MPLER");
            let side = ui.spacing().interact_size.y * 3.0;
            let pad = ui.add(egui::Button::new("A1").min_size(egui::vec2(side, side)));
            pad.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, "Pad A1, key 1")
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
