//! The s4mpler app: the main window, the Sources list, importing, the Play View's Pad
//! area, the Pad keys, the Settings window and the audio output.

mod audio;
mod import;
mod menu;
mod pad_area;
mod pad_settings;
mod settings;
mod settings_window;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{Pads, SampleRate, StereoBuffer};
use s4mpler_project::{Bank, Chop, Edit, OpenProject, PadId, PadSettings, Project, SourceId};
use s4mpler_ui::{SourceItem, SourceItemState};

use audio::{AudioOutput, OutputChoices, PadCommand};
pub use menu::install_menu_bar;
use menu::{MenuCommand, MenuCommands};
use pad_area::PadArea;
use settings::Settings;
pub use settings::default_path as default_settings_path;
use settings_window::Change;

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The size the main window opens at: it fits a 1440 × 900 screen under the menu bar,
/// and gives the Play View's large Pads room for a Chop's length and four modes.
pub const WINDOW_SIZE: egui::Vec2 = egui::vec2(1440.0, 860.0);

/// The decoded audio of a Project's Sources, each at its Source's own rate.
pub type SourceAudio = HashMap<SourceId, StereoBuffer>;

/// Opens the dialog that picks the files to import and returns them; none when the
/// user cancels.
pub type PickSources = Box<dyn FnMut() -> Vec<PathBuf>>;

/// The decoded audio of an imported Source and its copy at the engine rate.
struct LoadedSource {
    audio: s4mpler_media::SourceAudio,
    playback: StereoBuffer,
}

/// The running app.
pub struct App {
    host: cpal::Host,
    /// The engine Pads at their Sources' own rates; each audio restart converts them to
    /// the device's.
    pads: Pads,
    settings: Settings,
    settings_path: Option<PathBuf>,
    /// What the Settings window offers, while it is open.
    settings_window: Option<OutputChoices>,
    /// Why the last change of settings could not be applied.
    settings_error: Option<String>,
    audio: AudioOutput,
    pad_area: PadArea,
    project: OpenProject,
    /// The Pad Settings of a Pad while one of its Faders is dragged: the engine plays
    /// them already, and they become one edit when the drag ends.
    draft: Option<(PadId, PadSettings)>,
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
    /// Opens an empty Project kept in `project_folder`, with the test sound on Pad A1
    /// until Chops can be made (M1), and starts playing on `host` with the settings
    /// stored at `settings_path` (with no path, the defaults, and changes are not
    /// stored). `pick_sources` opens the file dialog of ⌘I and File > Import….
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project_folder: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        let project = Project::new();
        let mut pads = engine_pads(&project, &SourceAudio::new());
        let a1 = PadId::new(Bank::A, 1).expect("1 is a Pad number");
        pads[engine_pad(a1)].chop = Some(s4mpler_engine::test_sound());
        Self::open(
            cc,
            host,
            settings_path,
            project,
            pads,
            project_folder,
            pick_sources,
        )
    }

    /// Opens `project`, kept in `project_folder`, whose Sources hold `sources`, and
    /// starts playing its Pads on `host` with the settings stored at `settings_path`, as
    /// [`App::new`] does. A Chop whose Source has no audio in `sources` stays silent.
    /// `pick_sources` opens the file dialog of ⌘I and File > Import….
    pub fn with_project(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project: Project,
        sources: &SourceAudio,
        project_folder: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        let pads = engine_pads(&project, sources);
        Self::open(
            cc,
            host,
            settings_path,
            project,
            pads,
            project_folder,
            pick_sources,
        )
    }

    fn open(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project: Project,
        pads: Pads,
        project_folder: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let pad_area = PadArea::new(&pads);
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
            pad_area,
            project: OpenProject::new(project),
            draft: None,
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

    /// Makes the engine play `settings` on `pad` from its next buffer, without editing
    /// the Project.
    fn play_settings(&mut self, pad: PadId, settings: &PadSettings) {
        let engine = engine_settings(settings);
        let id = engine_pad(pad);
        if self.pads[id].settings != engine {
            self.pads[id].settings = engine;
            self.audio.send(PadCommand::SetSettings(id, engine));
        }
    }

    /// Makes the engine play the Pad Settings of every Pad of the Project, after an
    /// edit, an undo or a redo.
    fn play_project_settings(&mut self) {
        for pad in PadId::all() {
            let settings = self.project.project().pad(pad).settings;
            self.play_settings(pad, &settings);
        }
    }

    /// Sets the Pad Settings of `pad` as one undoable edit.
    fn edit_pad_settings(&mut self, pad: PadId, settings: PadSettings) {
        if self.project.project().pad(pad).settings == settings {
            return;
        }
        self.project
            .apply(Edit::SetPadSettings { pad, settings })
            .expect("every Pad takes Pad Settings");
        self.play_project_settings();
    }

    /// Undoes the last edit, or redoes the last edit undone, and plays the result.
    fn undo_or_redo(&mut self, redo: bool) {
        self.draft = None;
        let changed = if redo {
            self.project.redo()
        } else {
            self.project.undo()
        };
        if changed {
            self.play_project_settings();
        }
    }

    /// The Pad Settings panel of the selected Pad, right of the Pad area: an edit takes
    /// effect from the engine's next buffer; a dragged Fader's value is one edit when
    /// the drag ends.
    fn pad_settings(&mut self, ui: &mut egui::Ui) {
        let pad = self.pad_area.selected();
        let project = self.project.project();
        let content = project.pad(pad).clone();
        let source = content
            .chop
            .and_then(|chop| project.source(chop.source))
            .map(|source| source.file_name.clone());
        let shown = match self.draft {
            Some((draft_pad, settings)) if draft_pad == pad => settings,
            _ => content.settings,
        };
        let mut settings = shown;
        let interaction = pad_settings::show(
            ui,
            pad,
            &content,
            self.pad_area.chop_length(pad),
            source.as_deref(),
            &mut settings,
        );
        if settings != shown {
            if interaction.dragging {
                self.draft = Some((pad, settings));
                self.play_settings(pad, &settings);
            } else {
                self.draft = None;
                self.edit_pad_settings(pad, settings);
            }
        }
        if interaction.drag_stopped
            && let Some((pad, settings)) = self.draft.take()
        {
            self.edit_pad_settings(pad, settings);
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

        // A text field takes every key; a focused control takes the arrows.
        let typing = ui.ctx().text_edit_focused();
        let control_focused = ui.ctx().memory(|memory| memory.focused().is_some());
        let (key_redo, key_undo) = if typing {
            (false, false)
        } else {
            ui.input_mut(|input| {
                // ⇧⌘Z first: matching ignores an extra ⇧.
                let redo = input.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                );
                (
                    redo,
                    input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                )
            })
        };
        if key_undo || menu_commands.contains(&MenuCommand::Undo) {
            self.undo_or_redo(false);
        }
        if key_redo || menu_commands.contains(&MenuCommand::Redo) {
            self.undo_or_redo(true);
        }

        let mut commands = if typing {
            Vec::new()
        } else {
            ui.input(|input| self.pad_area.handle_keys(input, !control_focused))
        };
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
            ui.label(tokens.text.label_strong.job("S4MPLER", kit.colors.text));
            ui.add_space(tokens.space.s4);
            // The Play View: the Pad area on the left half, the Pad Settings of the
            // selected Pad on the right.
            let width = (ui.available_width() - tokens.space.s6) / 2.0;
            let column = egui::Layout::top_down(egui::Align::LEFT);
            ui.horizontal_top(|ui| {
                let size = egui::vec2(width, ui.available_height());
                ui.allocate_ui_with_layout(size, column, |ui| {
                    ui.set_width(width);
                    commands.extend(self.pad_area.show(ui, self.project.project()));
                });
                ui.add_space(tokens.space.s6 - ui.spacing().item_spacing.x);
                ui.allocate_ui_with_layout(size, column, |ui| {
                    ui.set_width(width);
                    self.pad_settings(ui);
                });
            });
        });
        for command in commands {
            self.audio.send(command);
        }
        self.show_settings(ui.ctx());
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
        attack: duration(settings.attack.get()),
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
        release: duration(settings.release.get()),
    }
}

/// `seconds`, a time a Project keeps as `f32`, rounded to whole microseconds, so that
/// 10 ms is 480 frames at 48 kHz rather than the 479 its `f32` falls just short of.
fn duration(seconds: f32) -> Duration {
    let micros = (f64::from(seconds) * 1e6).round();
    Duration::from_secs_f64(micros / 1e6)
}
