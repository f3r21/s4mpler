//! The s4mpler app: the main window, the Play View and the Chop View with the Sources
//! list, importing, the Pad keys, the Settings window and the audio output.

mod audio;
mod chop_view;
mod import;
mod menu;
mod pad_area;
mod settings;
mod settings_window;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{FrameCount, Pads, SampleRate, StereoBuffer};
use s4mpler_media::{PeakPyramid, PendingPeaks};
use s4mpler_project::{
    Bank, Chop, Edit, OpenProject, PadId, PadSettings, Project, SourceFrames, SourceId,
};
use s4mpler_ui::{
    Button, Choice, Glyph, KeyCap, PadSize, Readout, Segmented, SourceItem, SourceItemState,
};

use audio::{AudioOutput, OutputChoices, SourcePlayback};
use chop_view::{ChopViewState, ShownSource, SourceWaveform};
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

/// How often the window redraws while the Source plays, so the playhead moves.
const PLAYHEAD_REFRESH: Duration = Duration::from_millis(16);

/// The decoded audio of a Source, its copy at the engine rate and its peaks.
struct LoadedSource {
    audio: Arc<s4mpler_media::SourceAudio>,
    playback: Arc<StereoBuffer>,
    /// The peak pyramid, once built.
    peaks: Option<PeakPyramid>,
    /// The peak pyramid while it is being built in the background.
    pending: Option<PendingPeaks>,
}

impl LoadedSource {
    /// `audio`, with its copy at `rate` and its peaks being built in the background;
    /// `ctx` redraws when they are ready.
    fn new(audio: s4mpler_media::SourceAudio, rate: SampleRate, ctx: &egui::Context) -> Self {
        let audio = Arc::new(audio);
        let playback = Arc::new(audio.playback_copy(rate));
        let ctx = ctx.clone();
        let pending =
            PeakPyramid::build_in_background(Arc::clone(&audio), move || ctx.request_repaint());
        Self {
            audio,
            playback,
            peaks: None,
            pending: Some(pending),
        }
    }

    /// Takes the peaks if they were built since the last call.
    fn collect_peaks(&mut self) {
        if let Some(peaks) = self.pending.as_ref().and_then(PendingPeaks::try_take) {
            self.peaks = Some(peaks);
            self.pending = None;
        }
    }
}

/// The two screens of the main window; Tab switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Chop,
    Play,
}

/// Whether the shown Source plays (Space in the Chop View).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transport {
    Stopped,
    Playing,
    /// Asked to stop; the audio thread has not reported where yet.
    Stopping,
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
    project_folder: PathBuf,
    loaded: BTreeMap<SourceId, LoadedSource>,
    /// The Source the Chop View shows.
    shown_source: Option<SourceId>,
    view: View,
    /// Where the shown Source plays from.
    playhead: SourceFrames,
    transport: Transport,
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
        let mut app = Self::open(
            cc,
            host,
            settings_path,
            project,
            pads,
            project_folder,
            pick_sources,
        )?;
        let rate = app.audio.sample_rate();
        for source in app.project.project().sources() {
            if let Some(audio) = sources.get(&source.id) {
                let audio = s4mpler_media::SourceAudio::from_stereo(audio);
                app.loaded
                    .insert(source.id, LoadedSource::new(audio, rate, &cc.egui_ctx));
            }
        }
        app.shown_source = app
            .project
            .project()
            .sources()
            .first()
            .map(|source| source.id);
        Ok(app)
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
        let pad_area = PadArea::new(&project, &pads);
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
            project_folder,
            loaded: BTreeMap::new(),
            shown_source: None,
            view: View::Play,
            playhead: SourceFrames(0),
            transport: Transport::Stopped,
            import_messages: Vec::new(),
            pick_sources,
            menu_commands: MenuCommands::new(&cc.egui_ctx),
        })
    }

    /// The open Project.
    pub fn project(&self) -> &Project {
        self.project.project()
    }

    /// Whether the peaks of every loaded Source are built, so every waveform is drawn.
    pub fn waveforms_ready(&self) -> bool {
        self.loaded.values().all(|loaded| loaded.peaks.is_some())
    }

    /// Imports each file of `paths` as a Source, in order, and shows the last one
    /// imported in the Chop View. Each refused file leaves a message under the Sources
    /// list; the Project keeps the others.
    fn import(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        self.view = View::Chop;
        self.import_messages.clear();
        let rate = self.audio.sample_rate();
        for path in paths {
            match import::import(path, self.project.project(), &self.project_folder) {
                Ok(imported) => {
                    let id = imported.source.id;
                    self.project
                        .apply(Edit::AddSource(imported.source))
                        .expect("an imported Source has a free id");
                    self.loaded
                        .insert(id, LoadedSource::new(imported.audio, rate, ctx));
                    self.show_source(id);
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
                loaded.playback = Arc::new(loaded.audio.playback_copy(rate));
            }
        }
    }

    /// Shows `id` in the Chop View, stopping the Source playing and putting the playhead
    /// at its start.
    fn show_source(&mut self, id: SourceId) {
        if self.shown_source != Some(id) {
            self.stop_source();
            self.transport = Transport::Stopped;
            self.playhead = SourceFrames(0);
        }
        self.shown_source = Some(id);
    }

    /// The shown Source's frame `position`, a frame of its copy at the engine rate.
    fn source_frame(&self, FrameCount(position): FrameCount) -> SourceFrames {
        let source_rate = self
            .shown_source
            .and_then(|id| self.project.project().source(id))
            .map_or(1, |source| u64::from(source.sample_rate));
        let engine_rate = u64::from(self.audio.sample_rate().hz());
        SourceFrames((position as u64 * source_rate + engine_rate / 2) / engine_rate.max(1))
    }

    /// Plays the shown Source from the playhead, or from its start when the playhead is
    /// at its end.
    fn play_source(&mut self) {
        let Some(id) = self.shown_source else { return };
        let (Some(source), Some(loaded)) =
            (self.project.project().source(id), self.loaded.get(&id))
        else {
            return;
        };
        if self.playhead.0 >= source.length.0 {
            self.playhead = SourceFrames(0);
        }
        let engine_rate = u64::from(self.audio.sample_rate().hz());
        let source_rate = u64::from(source.sample_rate).max(1);
        let from = (self.playhead.0 * engine_rate + source_rate / 2) / source_rate;
        let playback = Arc::clone(&loaded.playback);
        self.audio.play_source(playback, FrameCount(from as usize));
        self.transport = Transport::Playing;
    }

    /// Asks the engine to stop the Source; the playhead follows where it stopped.
    fn stop_source(&mut self) {
        if self.transport == Transport::Playing {
            self.audio.stop_source();
            self.transport = Transport::Stopping;
        }
    }

    /// Space in the Chop View: plays the shown Source, or stops it.
    fn toggle_source(&mut self) {
        match self.transport {
            Transport::Stopped => self.play_source(),
            Transport::Playing | Transport::Stopping => self.stop_source(),
        }
    }

    /// Moves the playhead with the Source while it plays, and to where it stopped.
    fn follow_playback(&mut self, ctx: &egui::Context) {
        if self.transport == Transport::Stopped {
            return;
        }
        match self.audio.source_playback() {
            SourcePlayback::Pending => {}
            SourcePlayback::Playing(position) => self.playhead = self.source_frame(position),
            SourcePlayback::Stopped(position) => {
                self.playhead = self.source_frame(position);
                self.transport = Transport::Stopped;
            }
        }
        if self.transport != Transport::Stopped {
            ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
    }

    /// The toolbar: the wordmark, the view switch and, in the Chop View, the transport
    /// and the playhead's time.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.label(tokens.text.label_strong.job("S4MPLER", kit.colors.text));
            ui.add_space(tokens.space.s4);
            let views = [
                Choice::new(View::Chop, "CHOP"),
                Choice::new(View::Play, "PLAY"),
            ];
            ui.add(Segmented::new("View", &mut self.view, &views));
            ui.add(KeyCap::new("Tab"));
            if self.view != View::Chop {
                return;
            }
            let Some(source) = self
                .shown_source
                .and_then(|id| self.project.project().source(id))
            else {
                return;
            };
            let length = format!(
                " / {}",
                import::format_time(source.length.0, source.sample_rate)
            );
            let time = import::format_time(self.playhead.0, source.sample_rate);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(Readout::new("Playhead", &time).suffix(&length));
                let playing = self.transport == Transport::Playing;
                let button = if playing {
                    Button::icon("Stop", Glyph::Stop)
                } else {
                    Button::icon("Play", Glyph::Play)
                };
                if ui.add(button.shortcut("Space").live(playing)).clicked() {
                    self.toggle_source();
                }
            });
        });
    }

    /// The Sources list on the left (`design/screens/m1/chop-view.png`): every Source of
    /// the Project, a click shows one, then the messages of the last import.
    fn source_list(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        ui.label(tokens.text.label.job("SOURCES", kit.colors.text_4));
        ui.add_space(tokens.space.s3);
        let project = self.project.project();
        let mut clicked = None;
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
                clicked = Some(source.id);
            }
        }
        for message in &self.import_messages {
            ui.add_space(tokens.space.s3);
            ui.label(tokens.text.body.job(message, kit.colors.danger));
        }
        if let Some(id) = clicked {
            self.show_source(id);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.audio.log_errors();
        self.convert_sources_to(self.audio.sample_rate());
        for loaded in self.loaded.values_mut() {
            loaded.collect_peaks();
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
            self.import(&picked, &ctx);
        }
        let dropped = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_owned())
                .collect::<Vec<_>>()
        });
        self.import(&dropped, &ctx);

        if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
            // Tab switches the view rather than moving keyboard focus.
            ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            self.view = match self.view {
                View::Chop => View::Play,
                View::Play => View::Chop,
            };
        }
        if self.view == View::Chop
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            self.toggle_source();
        }
        self.follow_playback(&ctx);

        let mut commands = ui.input(|input| self.pad_area.handle_keys(input));
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let panel = egui::Frame::new()
            .fill(kit.colors.panel)
            .inner_margin(tokens.space.s4);
        egui::Panel::top("toolbar")
            .resizable(false)
            .frame(panel)
            .show(ui, |ui| self.toolbar(ui));
        if self.view == View::Chop {
            egui::Panel::left("sources")
                .resizable(false)
                .exact_size(s4mpler_ui::SOURCE_LIST_WIDTH)
                .frame(panel)
                .show(ui, |ui| self.source_list(ui));
        }
        let frame = egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(tokens.space.s4);
        egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| match self.view {
                View::Play => {
                    // The Pad area on the left half; the right half is kept for the Pad
                    // Settings panel (#39).
                    let width = (ui.available_width() - tokens.space.s6) / 2.0;
                    ui.allocate_ui(egui::vec2(width, ui.available_height()), |ui| {
                        commands.extend(self.pad_area.show(ui, PadSize::Large));
                    });
                }
                View::Chop => {
                    let shown = self.shown_source.and_then(|id| {
                        let source = self.project.project().source(id)?;
                        let waveform = self.loaded.get(&id).and_then(|loaded| {
                            Some(SourceWaveform {
                                audio: &loaded.audio,
                                peaks: loaded.peaks.as_ref()?,
                            })
                        });
                        Some(ShownSource { source, waveform })
                    });
                    let state = ChopViewState {
                        project: self.project.project(),
                        shown,
                        playhead: self.playhead,
                        playing: self.transport == Transport::Playing,
                    };
                    let input = chop_view::show(ui, &state, &mut self.pad_area);
                    commands.extend(input.commands);
                    if let Some(pad) = input.select {
                        self.pad_area.select(pad);
                        ui.ctx().request_repaint();
                    }
                    if let Some(playhead) = input.playhead {
                        self.playhead = playhead;
                        if self.transport == Transport::Playing {
                            self.play_source();
                        }
                        ui.ctx().request_repaint();
                    }
                }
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
