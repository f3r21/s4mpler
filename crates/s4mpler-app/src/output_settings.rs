//! The Settings window's changes to the audio output.

use eframe::egui;

use crate::App;
use crate::audio::{AudioOutput, OutputChoices};
use crate::engine_mapping::{chops_of, engine_pads_at, settings_of};
use crate::settings_window::{self, Change};

impl App {
    pub(crate) fn open_settings(&mut self) {
        self.settings_window = Some(OutputChoices::of(&self.host, self.audio.config()));
    }

    /// Restarts audio with `change` applied, keeping the Pads and the Project; stores the
    /// new settings once audio plays with them. If audio can't start with them, the old
    /// stream keeps playing and the window shows why.
    pub(crate) fn apply(&mut self, change: Change) {
        let mut settings = self.settings.clone();
        match change {
            Change::OutputDevice(name) => settings.output_device = Some(name),
            Change::SampleRate(rate) => settings.sample_rate = Some(rate.hz()),
            Change::BufferSize(size) => settings.buffer_size = size,
        }
        let project = self.project.project();
        let opened = AudioOutput::open(&self.host, &settings, |rate| {
            engine_pads_at(project, &mut self.loaded, rate)
        });
        match opened {
            Ok(audio) => {
                self.record_held_presses();
                self.audio = audio;
                self.engine_chops = chops_of(self.project.project());
                self.engine_settings = settings_of(self.project.project());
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

    pub(crate) fn show_settings(&mut self, ctx: &egui::Context) {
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
