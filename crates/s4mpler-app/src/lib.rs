//! The s4mpler app: the main window, the Pad keys and the audio output.

mod audio;
mod fonts;

use eframe::egui;

use audio::AudioOutput;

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
        let audio = AudioOutput::open(host, s4mpler_engine::test_sound())?;
        Ok(Self { audio })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.log_errors();
        if ui.input(pad_key_pressed) {
            self.audio.press_pad();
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

/// Whether the key of Pad 1 went down this frame. Keys are matched by physical
/// position when the platform reports it (`docs/specs/v1-overview.md`).
fn pad_key_pressed(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| {
        matches!(
            event,
            egui::Event::Key { key, physical_key, pressed: true, repeat: false, .. }
                if physical_key.unwrap_or(*key) == egui::Key::Num1
        )
    })
}
