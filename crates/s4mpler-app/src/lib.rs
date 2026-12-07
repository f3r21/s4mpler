//! The s4mpler app: the main window, the Pad keys, the Sources list, importing, Project
//! files and the audio output.

mod audio;
mod import;
mod menu;
mod project_files;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{Bank, PadId, Pads, SampleRate, StereoBuffer};
use s4mpler_media::SourceAudio;
use s4mpler_project::{Edit, OpenProject, Project, SourceId};
use s4mpler_ui::{Pad, PadPosition, PadState, SourceItem, SourceItemState};

use audio::{AudioOutput, PadCommand};
pub use menu::install_menu_bar;
use menu::{MenuCommand, MenuCommands};
use project_files::MissingSource;
pub use project_files::{ProjectDialogs, untitled_project_folder};

/// The Pad that plays the test sound until Sources come (M1).
const PAD_A1: PadId = PadId::new(Bank::A, 1).expect("1 is a Pad number");

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// How often the app writes the recovery copy of an open Project, in seconds (M1-AC-24).
const RECOVERY_INTERVAL: f64 = 60.0;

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
    /// The user chose `project_folder` by opening or saving; an untitled Project's
    /// folder is a temporary one.
    project_located: bool,
    /// The Project as last written to `project.json` or its recovery copy.
    last_written: Project,
    /// When the next recovery copy is due, on egui's clock; set at the first frame of
    /// each Project.
    recovery_due: Option<f64>,
    loaded: BTreeMap<SourceId, LoadedSource>,
    /// The Sources whose file can't be played, and why.
    missing: BTreeMap<SourceId, MissingSource>,
    /// The Source the Chop View shows.
    shown_source: Option<SourceId>,
    /// Why the files of the last import were refused, one message each.
    import_messages: Vec<String>,
    /// What went wrong opening or saving the Project, and its missing Sources.
    project_messages: Vec<String>,
    pick_sources: PickSources,
    dialogs: ProjectDialogs,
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
            project_located: false,
            last_written: Project::new(),
            recovery_due: None,
            loaded: BTreeMap::new(),
            missing: BTreeMap::new(),
            shown_source: None,
            import_messages: Vec::new(),
            project_messages: Vec::new(),
            pick_sources,
            dialogs: ProjectDialogs::default(),
            menu_commands: MenuCommands::new(&cc.egui_ctx),
        })
    }

    /// Answers File > New, Open…, Save and Save As… with `dialogs`; without them, the
    /// user cancels every dialog.
    #[must_use]
    pub fn with_project_dialogs(mut self, dialogs: ProjectDialogs) -> Self {
        self.dialogs = dialogs;
        self
    }

    /// The open Project.
    pub fn project(&self) -> &Project {
        self.project.project()
    }

    /// Replaces the open Project with `project`, kept in `folder`, with an empty history,
    /// and reads its Sources; a Source that can't be played is marked missing and named
    /// in a message.
    fn replace_project(&mut self, project: Project, folder: PathBuf, located: bool) {
        self.loaded.clear();
        self.missing.clear();
        self.import_messages.clear();
        self.project_messages.clear();
        let rate = self.audio.sample_rate();
        for source in project.sources() {
            match project_files::load_source(&folder, source) {
                Ok(audio) => {
                    let playback = audio.playback_copy(rate);
                    self.loaded
                        .insert(source.id, LoadedSource { audio, playback });
                }
                Err(missing) => {
                    let message = missing.message(source);
                    tracing::warn!("{message}");
                    self.project_messages.push(message);
                    self.missing.insert(source.id, missing);
                }
            }
        }
        self.shown_source = project.sources().first().map(|source| source.id);
        self.last_written = project.clone();
        self.project = OpenProject::new(project);
        self.project_folder = folder;
        self.project_located = located;
        self.recovery_due = None;
    }

    /// File > New: an empty, untitled Project.
    fn new_project(&mut self) {
        self.replace_project(Project::new(), untitled_project_folder(), false);
    }

    /// File > Open…: opens the Project folder the user picks, offering to restore its
    /// recovery copy when that is newer than its `project.json`.
    fn open_project(&mut self) {
        let Some(folder) = (self.dialogs.pick_project)() else {
            return;
        };
        let restore = Project::has_newer_recovery(&folder)
            && (self.dialogs.offer_restore)(&project_files::project_name(&folder));
        let loaded = if restore {
            Project::load_recovery(&folder)
        } else {
            Project::load(&folder)
        };
        match loaded {
            Ok(project) => self.replace_project(project, folder, true),
            Err(err) => {
                tracing::warn!("{} can't be opened: {err}", folder.display());
                self.project_messages = vec![format!(
                    "{} can't be opened: {}.",
                    project_files::display_name(&folder),
                    project_files::open_failure_reason(&err)
                )];
            }
        }
    }

    /// File > Save: saves where the Project was opened or last saved, or asks where.
    fn save_project(&mut self) {
        if self.project_located {
            self.save_into(self.project_folder.clone());
        } else {
            self.save_project_as();
        }
    }

    /// File > Save As…: saves the Project, with copies of its Sources, into a folder the
    /// user picks, and keeps working there.
    fn save_project_as(&mut self) {
        let Some(folder) = (self.dialogs.pick_save_location)() else {
            return;
        };
        let folder = project_files::with_project_extension(folder);
        if folder != self.project_folder
            && let Err(err) = project_files::copy_sources(
                &self.project_folder,
                &folder,
                self.project.project().sources(),
            )
        {
            self.save_failed(&folder, &err);
            return;
        }
        self.save_into(folder);
    }

    /// Writes the Project into `folder` and makes it the Project's folder.
    fn save_into(&mut self, folder: PathBuf) {
        match self.project.save(&folder) {
            Ok(()) => {
                self.last_written = self.project.project().clone();
                self.project_folder = folder;
                self.project_located = true;
            }
            Err(err) => self.save_failed(&folder, &err),
        }
    }

    /// Names `folder` and `err` in a message.
    fn save_failed(&mut self, folder: &std::path::Path, err: &dyn std::fmt::Display) {
        let message = format!(
            "{} can't be saved: {err}.",
            project_files::display_name(folder)
        );
        tracing::warn!("{message}");
        self.project_messages.push(message);
    }

    /// Writes the recovery copy when `RECOVERY_INTERVAL` has passed and the Project
    /// changed since it was last written, and asks egui to wake up when the next one is
    /// due.
    fn keep_recovery_copy(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|input| input.time);
        let due = *self.recovery_due.get_or_insert(now + RECOVERY_INTERVAL);
        if now >= due {
            let project = self.project.project();
            if *project != self.last_written {
                match project.save_recovery(&self.project_folder) {
                    Ok(()) => self.last_written = project.clone(),
                    Err(err) => tracing::warn!("the recovery copy can't be written: {err}"),
                }
            }
            self.recovery_due = Some(now + RECOVERY_INTERVAL);
        }
        let wait = self.recovery_due.map_or(RECOVERY_INTERVAL, |due| due - now);
        ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.0)));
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
            let missing = self.missing.get(&source.id);
            let state = SourceItemState {
                name: source.file_name.clone(),
                details: missing
                    .map(|missing| missing.details().to_owned())
                    .unwrap_or_else(|| {
                        format!(
                            "{} · {} · {channels} · {chops} {}",
                            import::format_time(source.length.0, source.sample_rate),
                            import::format_rate(source.sample_rate),
                            if chops == 1 { "Chop" } else { "Chops" },
                        )
                    }),
                shown: self.shown_source == Some(source.id),
                missing: missing.is_some(),
            };
            if ui.add(SourceItem::new(&state)).clicked() {
                self.shown_source = Some(source.id);
            }
        }
        for message in self.project_messages.iter().chain(&self.import_messages) {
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
        let mut commands: Vec<MenuCommand> = self.menu_commands.pending().collect();
        commands.extend(ui.input_mut(key_commands));
        for command in commands {
            match command {
                MenuCommand::Import => {
                    let picked = (self.pick_sources)();
                    self.import(&picked);
                }
                MenuCommand::New => self.new_project(),
                MenuCommand::Open => self.open_project(),
                MenuCommand::Save => self.save_project(),
                MenuCommand::SaveAs => self.save_project_as(),
            }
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
        self.keep_recovery_copy(ui.ctx());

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

/// The menu commands whose shortcuts were pressed in the window this frame. The menu
/// bar takes them first on macOS; this lets the app answer them without it, as in
/// tests. ⇧⌘S is matched before ⌘S, which would also match it.
fn key_commands(input: &mut egui::InputState) -> Vec<MenuCommand> {
    let command = egui::Modifiers::COMMAND;
    [
        (
            command | egui::Modifiers::SHIFT,
            egui::Key::S,
            MenuCommand::SaveAs,
        ),
        (command, egui::Key::S, MenuCommand::Save),
        (command, egui::Key::N, MenuCommand::New),
        (command, egui::Key::O, MenuCommand::Open),
        (command, egui::Key::I, MenuCommand::Import),
    ]
    .into_iter()
    .filter(|&(modifiers, key, _)| input.consume_key(modifiers, key))
    .map(|(_, _, command)| command)
    .collect()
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
