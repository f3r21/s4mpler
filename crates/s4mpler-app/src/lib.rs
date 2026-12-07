//! The s4mpler app: the main window, the Pad keys and the audio output.

mod audio;
mod fonts;

use anyhow::Context as _;
use eframe::egui;

use audio::AudioOutput;

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The test sound, written by `build.rs` from `s4mpler_engine::test_sound`.
const TEST_SOUND_WAV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test-sound.wav"));

/// The running app.
pub struct App {
    audio: AudioOutput,
}

impl App {
    /// Loads the fonts and starts playing on `host`'s default output device.
    pub fn new(cc: &eframe::CreationContext<'_>, host: &cpal::Host) -> anyhow::Result<Self> {
        fonts::install(&cc.egui_ctx);
        let pad = decode_wav(TEST_SOUND_WAV).context("decode the embedded test sound")?;
        let audio = AudioOutput::open(host, pad)?;
        Ok(Self { audio })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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

fn decode_wav(bytes: &[u8]) -> anyhow::Result<s4mpler_engine::StereoBuffer> {
    let mut reader = hound::WavReader::new(bytes)?;
    let spec = reader.spec();
    anyhow::ensure!(
        spec.channels == 2,
        "expected stereo, got {} channels",
        spec.channels
    );
    let samples: Vec<f32> = reader.samples::<f32>().collect::<Result<_, _>>()?;
    let frames = samples.as_chunks::<2>().0.to_vec();
    Ok(s4mpler_engine::StereoBuffer::new(
        s4mpler_engine::SampleRate::from_hz(spec.sample_rate),
        frames,
    ))
}
