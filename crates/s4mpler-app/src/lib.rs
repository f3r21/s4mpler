//! The s4mpler app: the main window, the Pad keys, the Sources list, importing and the
//! audio output.

mod audio;
mod import;
mod menu;

use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui;
use s4mpler_engine::{Bank, PadId, Pads, SampleRate, StereoBuffer};
use s4mpler_media::SourceAudio;
use s4mpler_project::{Edit, OpenProject, Project, SourceId};
use s4mpler_ui::{Pad, PadPosition, PadState, SourceItem, SourceItemState};

use audio::{AudioOutput, PadCommand};
pub use menu::install_menu_bar;
use menu::{MenuCommand, MenuCommands};

/// The Pad that plays the test sound until Sources come (M1).
const PAD_A1: PadId = PadId::new(Bank::A, 1).expect("1 is a Pad number");

/// Bytes of Source memory above which the app warns (NFR-5): 2 GB.
const SOURCES_MEMORY_WARNING: u64 = 2_000_000_000;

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
    audio: AudioOutput,
    project: OpenProject,
    project_folder: PathBuf,
    loaded: BTreeMap<SourceId, LoadedSource>,
    /// The Source the Chop View shows.
    shown_source: Option<SourceId>,
    /// Why the files of the last import were refused, one message each, and the memory
    /// warning if that import brought it.
    import_messages: Vec<String>,
    /// Whether this Project session has warned that its Sources take over 2 GB.
    memory_warned: bool,
    pick_sources: PickSources,
    menu_commands: MenuCommands,
}

impl App {
    /// Installs the look (fonts and the Instrument Kit) and starts playing on `host`'s
    /// default output device, with an empty Project kept in `project_folder`.
    /// `pick_sources` opens the file dialog of ⌘I and File > Import….
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        host: &cpal::Host,
        project_folder: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let mut pads = Pads::new();
        pads[PAD_A1].chop = Some(s4mpler_engine::test_sound());
        let audio = AudioOutput::open(host, &pads)?;
        Ok(Self {
            audio,
            project: OpenProject::new(Project::new()),
            project_folder,
            loaded: BTreeMap::new(),
            shown_source: None,
            import_messages: Vec::new(),
            memory_warned: false,
            pick_sources,
            menu_commands: MenuCommands::new(&cc.egui_ctx),
        })
    }

    /// The open Project.
    pub fn project(&self) -> &Project {
        self.project.project()
    }

    /// Whether the Source `id` is ready to play: its copy at the output device's rate is
    /// built.
    pub fn is_playable(&self, id: SourceId) -> bool {
        self.loaded
            .get(&id)
            .is_some_and(|loaded| loaded.playback.sample_rate() == self.audio.sample_rate())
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
        let bytes = self.sources_memory();
        if bytes > SOURCES_MEMORY_WARNING && !self.memory_warned {
            self.memory_warned = true;
            let message = format!(
                "The Sources of this Project take {:.2} GB of memory, over 2 GB; \
                 the Mac may run short of memory.",
                bytes as f64 / 1e9
            );
            tracing::warn!("{message}");
            self.import_messages.push(message);
        }
    }

    /// Bytes of memory the Sources take: their decoded audio and their engine-rate copies.
    fn sources_memory(&self) -> u64 {
        self.loaded
            .values()
            .map(|loaded| {
                let decoded = loaded.audio.frames() * loaded.audio.channels() as u64;
                let playback = loaded.playback.frames().len() as u64 * 2;
                (decoded + playback) * size_of::<f32>() as u64
            })
            .sum()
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
        let menu_import = self
            .menu_commands
            .pending()
            .any(|command| command == MenuCommand::Import);
        let key_import =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::I));
        if menu_import || key_import {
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
