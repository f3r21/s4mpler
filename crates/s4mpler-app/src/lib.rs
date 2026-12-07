//! The s4mpler app: the main window, the Play View's Pad area, the Pad keys and the audio
//! output.

mod audio;
mod pad_area;

use std::collections::HashMap;
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{Pads, StereoBuffer};
use s4mpler_project::{Bank, Chop, PadId, PadSettings, Project, SourceId};

use audio::AudioOutput;
use pad_area::PadArea;

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The size the main window opens at: it fits a 1440 × 900 screen under the menu bar,
/// and gives the Play View's large Pads room for a Chop's length and four modes.
pub const WINDOW_SIZE: egui::Vec2 = egui::vec2(1440.0, 860.0);

/// The decoded audio of a Project's Sources, each at its Source's own rate.
pub type SourceAudio = HashMap<SourceId, StereoBuffer>;

/// The running app.
pub struct App {
    audio: AudioOutput,
    pad_area: PadArea,
}

impl App {
    /// Opens an empty Project with the test sound on Pad A1, which stays until Sources
    /// can be imported (M1), and starts playing on `host`'s default output device.
    pub fn new(cc: &eframe::CreationContext<'_>, host: &cpal::Host) -> anyhow::Result<Self> {
        let project = Project::new();
        let mut pads = engine_pads(&project, &SourceAudio::new());
        let a1 = PadId::new(Bank::A, 1).expect("1 is a Pad number");
        pads[engine_pad(a1)].chop = Some(s4mpler_engine::test_sound());
        Self::open(cc, host, &project, pads)
    }

    /// Opens `project`, whose Sources hold `sources`, and starts playing its Pads on
    /// `host`'s default output device. A Chop whose Source has no audio in `sources`
    /// stays silent.
    pub fn with_project(
        cc: &eframe::CreationContext<'_>,
        host: &cpal::Host,
        project: &Project,
        sources: &SourceAudio,
    ) -> anyhow::Result<Self> {
        Self::open(cc, host, project, engine_pads(project, sources))
    }

    fn open(
        cc: &eframe::CreationContext<'_>,
        host: &cpal::Host,
        project: &Project,
        pads: Pads,
    ) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let pad_area = PadArea::new(project, &pads);
        let audio = AudioOutput::open(host, &pads)?;
        Ok(Self { audio, pad_area })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.log_errors();
        let mut commands = ui.input(|input| self.pad_area.handle_keys(input));
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let frame = egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(tokens.space.s4);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.label(tokens.text.label_strong.job("S4MPLER", kit.colors.text));
            ui.add_space(tokens.space.s4);
            // The Play View: the Pad area on the left half; the right half is kept for
            // the Pad Settings panel (#39).
            let width = (ui.available_width() - tokens.space.s6) / 2.0;
            ui.allocate_ui(egui::vec2(width, ui.available_height()), |ui| {
                commands.extend(self.pad_area.show(ui));
            });
        });
        for command in commands {
            self.audio.send(command);
        }
    }
}

/// The engine's id of the Project's Pad `id`.
pub(crate) fn engine_pad(id: PadId) -> s4mpler_engine::PadId {
    let bank = match id.bank() {
        Bank::A => s4mpler_engine::Bank::A,
        Bank::B => s4mpler_engine::Bank::B,
        Bank::C => s4mpler_engine::Bank::C,
        Bank::D => s4mpler_engine::Bank::D,
    };
    s4mpler_engine::PadId::new(bank, id.number()).expect("both number Pads 1 to 16")
}

/// The 64 Pads of `project` as the engine plays them, with each Chop's audio cut from
/// `sources` at its Source's rate.
fn engine_pads(project: &Project, sources: &SourceAudio) -> Pads {
    let mut pads = Pads::new();
    for id in PadId::all() {
        let pad = project.pad(id);
        let engine = &mut pads[engine_pad(id)];
        engine.chop = pad.chop.and_then(|chop| chop_audio(chop, sources));
        engine.settings = engine_settings(&pad.settings);
    }
    pads
}

/// The audio of `chop`, or `None` if its Source has no audio in `sources` or is shorter
/// than the Chop.
fn chop_audio(chop: Chop, sources: &SourceAudio) -> Option<StereoBuffer> {
    let source = sources.get(&chop.source)?;
    let start = usize::try_from(chop.start.0).ok()?;
    let end = usize::try_from(chop.end.0).ok()?;
    let frames = source.frames().get(start..end)?;
    Some(StereoBuffer::new(source.sample_rate(), frames.to_vec()))
}

/// The Pad Settings as the engine plays them.
fn engine_settings(settings: &PadSettings) -> s4mpler_engine::PadSettings {
    use s4mpler_project::{FilterType, TriggerMode, VoiceMode};
    s4mpler_engine::PadSettings {
        volume: settings.volume.decibels(),
        pan: settings.pan.get(),
        semitones: settings.semitones.get(),
        cents: settings.cents.get(),
        attack: Duration::from_secs_f32(settings.attack.get()),
        filter: s4mpler_engine::Filter {
            filter_type: match settings.filter.filter_type {
                FilterType::Off => s4mpler_engine::FilterType::Off,
                FilterType::LowPass => s4mpler_engine::FilterType::LowPass,
                FilterType::HighPass => s4mpler_engine::FilterType::HighPass,
            },
            cutoff: settings.filter.cutoff.get(),
            resonance: settings.filter.resonance.get(),
        },
        reverse: settings.reverse,
        looping: settings.looping,
        trigger_mode: match settings.trigger_mode {
            TriggerMode::OneShot => s4mpler_engine::TriggerMode::OneShot,
            TriggerMode::Gate => s4mpler_engine::TriggerMode::Gate,
        },
        voice_mode: match settings.voice_mode {
            VoiceMode::Mono => s4mpler_engine::VoiceMode::Mono,
            VoiceMode::Poly => s4mpler_engine::VoiceMode::Poly,
        },
        choke_group: s4mpler_engine::ChokeGroup::new(settings.choke_group.get()),
        release: Duration::from_secs_f32(settings.release.get()),
    }
}
