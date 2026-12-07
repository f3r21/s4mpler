//! The s4mpler app: the main window, the Pad keys, the Sources list, importing, the
//! Settings window and the audio output.

mod audio;
mod import;
mod menu;
mod settings;
mod settings_window;

use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui;
use s4mpler_engine::{Bank, PadId, Pads, SampleRate, StereoBuffer};
use s4mpler_media::SourceAudio;
use s4mpler_project::{Edit, OpenProject, Project, SourceId};
use s4mpler_ui::{Pad, PadPosition, PadState, SourceItem, SourceItemState};

use audio::{AudioOutput, OutputChoices, PadCommand};
pub use menu::install_menu_bar;
use menu::{MenuCommand, MenuCommands};
use settings::Settings;
pub use settings::default_path as default_settings_path;
use settings_window::Change;

/// The Pad that plays the test sound until Sources come (M1).
const PAD_A1: PadId = PadId::new(Bank::A, 1).expect("1 is a Pad number");

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// Opens the dialog that picks the files to import and returns them; none when the
/// user cancels.
pub type PickSources = Box<dyn FnMut() -> Vec<PathBuf>>;

/// The decoded audio of a Source and its copy at the engine rate.
struct LoadedSource {
    audio: SourceAudio,
    playback: StereoBuffer,
}

/// The running app.
pub struct App {
    host: cpal::Host,
    /// The test sound's Pad at its own rate; each audio restart converts it to the
    /// device's.
    pads: Pads,
    settings: Settings,
    settings_path: Option<PathBuf>,
    /// What the Settings window offers, while it is open.
    settings_window: Option<OutputChoices>,
    /// Why the last change of settings could not be applied.
    settings_error: Option<String>,
    audio: AudioOutput,
    project: OpenProject,
    project_folder: PathBuf,
    loaded: BTreeMap<SourceId, LoadedSource>,
    /// The Source the Chop View shows.
    shown_source: Option<SourceId>,
    /// Why the files of the last import were refused, one message each.
    import_messages: Vec<String>,
    pick_sources: PickSources,
    menu_commands: MenuCommands,
}

impl App {
    /// Installs the look (fonts and the Instrument Kit) and starts playing on `host`
    /// with the settings stored at `settings_path` (with no path, the defaults, and
    /// changes are not stored), with an empty Project kept in `project_folder`.
    /// `pick_sources` opens the file dialog of ⌘I and File > Import….
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project_folder: PathBuf,
        pick_sources: PickSources,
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
            settings_window: None,
            settings_error: None,
            audio,
            project: OpenProject::new(Project::new()),
            project_folder,
            loaded: BTreeMap::new(),
            shown_source: None,
            import_messages: Vec::new(),
            pick_sources,
            menu_commands: MenuCommands::new(&cc.egui_ctx),
        })
    }

    /// The open Project.
    pub fn project(&self) -> &Project {
        self.project.project()
    }

    /// Imports each file of `paths` as a Source, in order, and shows the last one
    /// imported. Each refused file leaves a message; the Project keeps the others.
    fn import(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        self.import_messages.clear();
        let rate = self.audio.sample_rate();
        for path in paths {
            match import::import(path, self.project.project(), &self.project_folder) {
                Ok(imported) => {
                    let id = imported.source.id;
                    self.project
                        .apply(Edit::AddSource(imported.source))
                        .expect("an imported Source has a free id");
                    let playback = imported.audio.playback_copy(rate);
                    self.loaded.insert(
                        id,
                        LoadedSource {
                            audio: imported.audio,
                            playback,
                        },
                    );
                    self.shown_source = Some(id);
                }
                Err(message) => {
                    tracing::warn!("{message}");
                    self.import_messages.push(message);
                }
            }
        }
    }

    fn open_settings(&mut self) {
        self.settings_window = Some(OutputChoices::of(&self.host, self.audio.config()));
    }

    /// Restarts audio with `change` applied, keeping the Pads and the Project; stores the
    /// new settings once audio plays with them. If audio can't start with them, the old
    /// stream keeps playing and the window shows why.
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

    /// Rebuilds the engine-rate copy of every Source not at `rate`, after the device
    /// rate changed.
    fn convert_sources_to(&mut self, rate: SampleRate) {
        for loaded in self.loaded.values_mut() {
            if loaded.playback.sample_rate() != rate {
                loaded.playback = loaded.audio.playback_copy(rate);
            }
        }
    }

    /// The Sources list on the left (`design/screens/m1/chop-view.png`): every Source of
    /// the Project, a click shows one, then the messages of the last import.
    fn source_list(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        ui.label(tokens.text.label.job("SOURCES", kit.colors.text_4));
        ui.add_space(tokens.space.s3);
        let project = self.project.project();
        for source in project.sources() {
            let chops = s4mpler_project::PadId::all()
                .filter(|&pad| {
                    project
                        .pad(pad)
                        .chop
                        .is_some_and(|chop| chop.source == source.id)
                })
                .count();
            let channels = match source.channels {
                s4mpler_project::Channels::Mono => "mono",
                s4mpler_project::Channels::Stereo => "stereo",
            };
            let state = SourceItemState {
                name: source.file_name.clone(),
                details: format!(
                    "{} · {} · {channels} · {chops} {}",
                    import::format_time(source.length.0, source.sample_rate),
                    import::format_rate(source.sample_rate),
                    if chops == 1 { "Chop" } else { "Chops" },
                ),
                shown: self.shown_source == Some(source.id),
                missing: false,
            };
            if ui.add(SourceItem::new(&state)).clicked() {
                self.shown_source = Some(source.id);
            }
        }
        for message in &self.import_messages {
            ui.add_space(tokens.space.s3);
            ui.label(tokens.text.body.job(message, kit.colors.danger));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.log_errors();
        self.convert_sources_to(self.audio.sample_rate());
        for command in ui.input(pad_commands) {
            self.audio.send(command);
        }
        let menu_commands: Vec<MenuCommand> = self.menu_commands.pending().collect();
        let key_settings =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma));
        if key_settings || menu_commands.contains(&MenuCommand::OpenSettings) {
            self.open_settings();
        }
        let key_import =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::I));
        if key_import || menu_commands.contains(&MenuCommand::Import) {
            let picked = (self.pick_sources)();
            self.import(&picked);
        }
        let dropped = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_owned())
                .collect::<Vec<_>>()
        });
        self.import(&dropped);

        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let panel = egui::Frame::new()
            .fill(kit.colors.panel)
            .inner_margin(tokens.space.s4);
        egui::Panel::left("sources")
            .resizable(false)
            .exact_size(s4mpler_ui::SOURCE_LIST_WIDTH)
            .frame(panel)
            .show(ui, |ui| self.source_list(ui));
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
