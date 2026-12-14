//! The Settings window: output device, sample rate and buffer size (#41).

use eframe::egui;
use s4mpler_engine::SampleRate;
use s4mpler_ui::{Choice, Segmented, Select, active_kit, tokens};

use crate::audio::{OutputChoices, OutputConfig};
use crate::settings::BufferSize;

/// The window's title, also its accessible name.
pub const TITLE: &str = "Settings";

/// A setting the user changed in the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Play on the output device of this name.
    OutputDevice(String),
    /// Play at this sample rate.
    SampleRate(SampleRate),
    /// Play in buffers of this size.
    BufferSize(BufferSize),
}

/// Shows the window while `open` is true, offering `choices` with `config`, what the
/// audio plays at now, chosen, and `error` under them. Returns the setting the user
/// changed this frame.
pub fn show(
    ctx: &egui::Context,
    open: &mut bool,
    choices: &OutputChoices,
    config: &OutputConfig,
    error: Option<&str>,
) -> Option<Change> {
    egui::Window::new(TITLE)
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| contents(ui, choices, config, error))
        .and_then(|window| window.inner)
        .flatten()
}

fn contents(
    ui: &mut egui::Ui,
    choices: &OutputChoices,
    config: &OutputConfig,
    error: Option<&str>,
) -> Option<Change> {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let section = |ui: &mut egui::Ui, label: &str| {
        ui.label(tokens.text.label.job(label, kit.colors.text_4));
    };
    ui.spacing_mut().item_spacing.y = tokens.space.s1;
    let mut change = None;

    section(ui, "OUTPUT DEVICE");
    let devices: Vec<Choice<String>> = choices
        .devices
        .iter()
        .map(|name| Choice::new(name.clone(), name.clone()))
        .collect();
    let mut device = config.device.clone();
    if ui
        .add(Select::new("Output device", &mut device, &devices))
        .changed()
    {
        change = Some(Change::OutputDevice(device));
    }

    ui.add_space(tokens.space.s3);
    section(ui, "SAMPLE RATE");
    let rates: Vec<Choice<SampleRate>> = choices
        .sample_rates
        .iter()
        .map(|&rate| Choice::number(rate, rate_label(rate)))
        .collect();
    let mut rate = config.sample_rate;
    if ui
        .add(Segmented::new("Sample rate", &mut rate, &rates))
        .changed()
    {
        change = Some(Change::SampleRate(rate));
    }

    ui.add_space(tokens.space.s3);
    section(ui, "BUFFER SIZE · FRAMES");
    let sizes: Vec<Choice<Option<BufferSize>>> = BufferSize::ALL
        .into_iter()
        .map(|size| {
            Choice::number(Some(size), size.frames().to_string())
                .enabled(choices.buffer_sizes.contains(&size))
        })
        .collect();
    let mut size = config
        .buffer_frames
        .and_then(|frames| BufferSize::try_from(frames).ok());
    if ui
        .add(Segmented::new("Buffer size", &mut size, &sizes))
        .changed()
        && let Some(size) = size
    {
        change = Some(Change::BufferSize(size));
    }

    if let Some(error) = error {
        ui.add_space(tokens.space.s3);
        ui.label(tokens.text.body.job(error, kit.colors.danger));
    }
    change
}

/// `rate` as the window shows it: `44.1 kHz`, `48 kHz`.
fn rate_label(rate: SampleRate) -> String {
    let hz = rate.hz();
    match (hz / 1000, hz % 1000 / 100) {
        (khz, 0) => format!("{khz} kHz"),
        (khz, tenths) => format!("{khz}.{tenths} kHz"),
    }
}
