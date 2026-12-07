//! The s4mpler app: the main window, the Pad keys, the Settings window, the menu bar
//! and the audio output.

mod audio;
mod menu;
mod settings;
mod settings_window;

use std::path::PathBuf;

use eframe::egui;
use s4mpler_ui::{Pad, PadPosition, PadState};

use s4mpler_engine::{Bank, PadId, Pads};

use audio::{AudioOutput, OutputChoices, PadCommand};
use menu::{Command, MenuBar};
use settings::Settings;
pub use settings::default_path as default_settings_path;
use settings_window::Change;

/// The Pad that plays the test sound until Sources come (M1).
const PAD_A1: PadId = PadId::new(Bank::A, 1).expect("1 is a Pad number");

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The running app.
pub struct App {
    host: cpal::Host,
    /// The Chops at their own rate; each audio restart converts them to the device's.
    pads: Pads,
    settings: Settings,
    settings_path: Option<PathBuf>,
    audio: AudioOutput,
    /// What the Settings window offers, while it is open.
    settings_window: Option<OutputChoices>,
    /// Why the last change of settings could not be applied.
    settings_error: Option<String>,
    menu_bar: Option<MenuBar>,
}

impl App {
    /// Installs the look (fonts and the Instrument Kit) and starts playing on `host`
    /// with the settings stored at `settings_path`; with no path, the defaults, and
    /// changes are not stored.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let mut pads = Pads::new();
        pads[PAD_A1].chop = Some(s4mpler_engine::test_sound());
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let audio = AudioOutput::open(&host, &pads, &settings)?;
        Ok(Self {
            host,
            pads,
            settings,
            settings_path,
            audio,
            settings_window: None,
            settings_error: None,
            menu_bar: None,
        })
    }

    /// The same app with its native menu bar. Call it on the main thread.
    pub fn with_menu_bar(mut self, ctx: &egui::Context) -> anyhow::Result<Self> {
        self.menu_bar = Some(MenuBar::install(ctx)?);
        Ok(self)
    }

    fn open_settings(&mut self) {
        self.settings_window = Some(OutputChoices::of(&self.host, self.audio.config()));
    }

    /// Restarts audio with `change` applied, keeping the Pads; stores the new settings
    /// once audio plays with them. If audio can't start with them, the old stream keeps
    /// playing and the window shows why.
    fn apply(&mut self, change: Change) {
        let mut settings = self.settings.clone();
        match change {
            Change::OutputDevice(name) => settings.output_device = Some(name),
            Change::SampleRate(rate) => settings.sample_rate = Some(rate.hz()),
            Change::BufferSize(size) => settings.buffer_size = size,
        }
        match AudioOutput::open(&self.host, &self.pads, &settings) {
            Ok(audio) => {
                self.audio = audio;
                self.settings = settings;
                self.settings_error = None;
                if let Some(path) = &self.settings_path
                    && let Err(err) = self.settings.save(path)
                {
                    tracing::error!("settings not stored: {err:#}");
                }
            }
            Err(err) => {
                tracing::error!("audio restart failed: {err:#}");
                let device = settings
                    .output_device
                    .unwrap_or_else(|| self.audio.config().device.clone());
                self.settings_error = Some(format!("{device} can't play: {err:#}."));
            }
        }
        self.open_settings();
    }

    fn show_settings(&mut self, ctx: &egui::Context) {
        let Some(choices) = &self.settings_window else {
            return;
        };
        let mut open = true;
        let change = settings_window::show(
            ctx,
            &mut open,
            choices,
            self.audio.config(),
            self.settings_error.as_deref(),
        );
        if !open {
            self.settings_window = None;
            self.settings_error = None;
        } else if let Some(change) = change {
            self.apply(change);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.log_errors();
        let menu_commands = self.menu_bar.as_ref().map(MenuBar::chosen);
        let settings_key =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma));
        if settings_key || menu_commands.is_some_and(|c| c.contains(&Command::OpenSettings)) {
            self.open_settings();
        }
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
        self.show_settings(ui.ctx());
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
