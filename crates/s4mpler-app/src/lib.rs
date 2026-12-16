//! The s4mpler app: the main window, the Play View and the Chop View with the Sources
//! list, importing, Project files, the Pad keys, the Settings window and the audio
//! output.

mod audio;
mod chop_view;
mod editing;
mod engine_mapping;
mod export;
mod import;
mod log_file;
mod menu;
mod output_settings;
mod overdub;
mod pad_area;
mod pad_settings;
mod panels;
mod pattern_list;
mod project_files;
mod right_panel;
mod session;
mod settings;
mod settings_window;
mod shortcuts;
mod song_strip;
mod status_bar;
mod termination;
mod transport;
mod transport_bar;
mod window;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_media::{PeakPyramid, PendingPeaks};
use s4mpler_project::{
    Chop, OpenProject, PadId, PadSettings, PatternId, Project, Quantize, RecoverableProject,
    SourceFrames, SourceId, Swing, UntitledProjects,
};

use audio::{AudioOutput, OutputChoices};
use engine_mapping::{chops_of, engine_pads_at, settings_of};
pub use export::{Exported, export_chop_files, export_midi, export_mixdown, export_stems};
pub use import::IMPORT_EXTENSIONS;
pub use log_file::{
    ShowInFinder, default_path as default_log_path, show_in_finder, subscriber as log_subscriber,
};
use menu::MenuCommands;
pub use menu::install_menu_bar;
use pad_area::PadArea;
use pattern_list::PatternChoice;
use project_files::MissingSource;
pub use project_files::{
    MoveToTrash, ProjectDialogs, SaveChanges, SaveChangesAnswer, default_untitled_directory,
    move_to_trash,
};
use right_panel::{HitDraft, RightPanel};
use settings::Settings;
pub use settings::default_path as default_settings_path;
use song_strip::SongStrip;
use status_bar::StatusMessage;
pub use termination::{TerminationReply, termination_requests};
use transport_bar::TransportSettings;

/// Bytes of Source memory above which the app warns (NFR-5): 2 GB.
const SOURCES_MEMORY_WARNING: u64 = 2_000_000_000;

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The size the main window opens at.
#[must_use]
pub fn window_size() -> egui::Vec2 {
    let component = &s4mpler_ui::tokens().component;
    egui::vec2(component.window_w, component.window_h)
}

/// The smallest size the user can give the main window: the Play View's panels have no room
/// in a narrower or lower one.
#[must_use]
pub fn window_min_size() -> egui::Vec2 {
    let component = &s4mpler_ui::tokens().component;
    egui::vec2(component.window_min_w, component.window_min_h)
}

/// How often the app writes the recovery copy of an open Project, in seconds (M1-AC-24).
const RECOVERY_INTERVAL: f64 = 60.0;

/// The decoded audio of a Project's Sources, each at its Source's own rate.
pub type SourceAudio = HashMap<SourceId, StereoBuffer>;

/// Opens the dialog that picks the files to import and returns them; none when the
/// user cancels.
pub type PickSources = Box<dyn FnMut() -> Vec<PathBuf>>;

/// What Help > Show Log in Finder says when there is no log file.
const NO_LOG_FILE: &str = "The log can't be shown: there is no log file.";

/// How far a boundary moves to snap to a zero crossing (M1-AC-08).
const SNAP_DISTANCE: Duration = Duration::from_millis(5);

/// The lowest volume above silence that a volume control's gestures set, in dB; below it
/// is −∞ dB.
const VOLUME_FLOOR: f32 = -60.0;

/// How often the window redraws while the Source, a Pattern or the Song plays, so the playhead moves.
const PLAYHEAD_REFRESH: Duration = Duration::from_millis(16);

/// The decoded audio of a Source, its copy at the engine rate and its peaks.
struct LoadedSource {
    audio: Arc<s4mpler_media::SourceAudio>,
    playback: Arc<StereoBuffer>,
    /// The peak pyramid, once built.
    peaks: Option<PeakPyramid>,
    /// The peak pyramid while it is being built in the background, kept until its thread
    /// ends: that thread asks for a frame after the pyramid is ready to take.
    pending: Option<PendingPeaks>,
}

impl LoadedSource {
    /// `audio`, with `playback`, its copy at the engine rate, and its peaks being built
    /// in the background; `ctx` redraws when they are ready.
    fn new(audio: s4mpler_media::SourceAudio, playback: StereoBuffer, ctx: &egui::Context) -> Self {
        let audio = Arc::new(audio);
        let playback = Arc::new(playback);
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

    /// Takes the peaks if they were built since the last call; returns whether they were.
    /// Lets go of their thread once it has ended, after they were taken.
    fn collect_peaks(&mut self) -> bool {
        let Some(pending) = &self.pending else {
            return false;
        };
        if let Some(peaks) = pending.try_take() {
            self.peaks = Some(peaks);
            return true;
        }
        if self.peaks.is_some() && pending.is_finished() {
            self.pending = None;
        }
        false
    }

    /// Rebuilds the copy at the engine rate if it is not at `rate`, after the device rate
    /// changed.
    fn convert_to(&mut self, rate: SampleRate) {
        if self.playback.sample_rate() != rate {
            self.playback = Arc::new(self.audio.playback_copy(rate));
        }
    }
}

/// The two screens of the main window; ⌘1 and ⌘2 show them.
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

/// What the Zoom was framed on: the shown Source and the selected Pad, if it holds a
/// Chop of that Source.
type FramedOn = (SourceId, Option<PadId>);

/// The untitled Projects that a crash left with a recovery copy.
struct UntitledRestore {
    /// In the order of [`UntitledProjects::clean_up`].
    projects: Vec<RecoverableProject>,
    /// Where the folder of one whose recovery copy can't be read goes.
    move_to_trash: MoveToTrash,
    /// The user cancelled the question about unsaved changes that came before the offer:
    /// it waits until the Project has none, without asking again.
    waiting: bool,
}

/// The running app.
pub struct App {
    host: cpal::Host,
    settings: Settings,
    settings_path: Option<PathBuf>,
    /// What the Settings window offers, while it is open.
    settings_window: Option<OutputChoices>,
    /// Why the last change of settings could not be applied.
    settings_error: Option<String>,
    audio: AudioOutput,
    pad_area: PadArea,
    project: OpenProject,
    /// The current Pattern, the one that plays and the one due next.
    patterns: PatternChoice,
    /// The selected Song Entry and the one that plays.
    song: SongStrip,
    /// What the status bar says in place of the keys, for a few seconds.
    status_message: Option<StatusMessage>,
    /// The Pad Settings of a Pad while one of its Faders is dragged: the engine plays
    /// them already, and they become one edit when the drag ends.
    draft: Option<(PadId, PadSettings)>,
    /// The Project Tempo and the Metronome volume while one of their Readouts is dragged:
    /// the engine plays them already, and they become one edit when the drag ends.
    transport_draft: Option<TransportSettings>,
    /// The Swing of a Pattern while its Readout is dragged; it becomes one edit when the drag
    /// ends.
    swing_draft: Option<(PatternId, Swing)>,
    /// The velocity or the length of a Hit while it is dragged in the Grid; it becomes one
    /// edit when the drag ends.
    hit_draft: Option<HitDraft>,
    /// What the right panel of the Play View shows.
    right_panel: RightPanel,
    /// Whether the Metronome clicks during playback (M).
    metronome: bool,
    /// The resolution recorded Hits move to, and that of the Steps shown.
    quantize: Quantize,
    /// Keeps the folders of untitled Projects.
    untitled: UntitledProjects,
    /// What a crash left to restore, until it is offered.
    untitled_restore: Option<UntitledRestore>,
    project_folder: PathBuf,
    /// The user chose `project_folder` by opening or saving; an untitled Project's
    /// folder is one of `untitled`.
    project_located: bool,
    /// The Project as last written to `project.json` or its recovery copy.
    last_written: Project,
    /// The Project as last saved or opened; `None` after restoring a recovery copy,
    /// which no save holds. The Project has unsaved changes when it differs.
    saved: Option<Project>,
    /// When the next recovery copy is due, on egui's clock; set at the first frame of
    /// each Project.
    recovery_due: Option<f64>,
    loaded: BTreeMap<SourceId, LoadedSource>,
    /// The Sources whose file can't be played, and why.
    missing: BTreeMap<SourceId, MissingSource>,
    /// The Source the Chop View shows.
    shown_source: Option<SourceId>,
    view: View,
    /// Where the shown Source plays from.
    playhead: SourceFrames,
    /// The range of the shown Source selected in the Overview or the Zoom, first frame
    /// first; Return or Make Chop turns it into a Chop.
    range: Option<[SourceFrames; 2]>,
    /// The Chop each Pad's audio in the engine was cut for; a Pad without one is absent.
    engine_chops: BTreeMap<PadId, Chop>,
    /// The Pad Settings the engine plays for each Pad.
    engine_settings: BTreeMap<PadId, PadSettings>,
    /// The frames the Zoom shows, and what it was framed on: the shown Source and the
    /// selected Pad if it holds a Chop of it. Another of either frames it anew.
    zoom: Option<(FramedOn, [SourceFrames; 2])>,
    /// Snap to zero crossing, in the Chop View's toolbar (M1-AC-08).
    snap: bool,
    /// The selected Chop as it shows while one of its edges is dragged; it becomes one
    /// edit when the drag ends.
    dragged_chop: Option<(PadId, Chop)>,
    /// Where the open Chop of Tap Chopping starts, and in which Source: the last tap
    /// while the Source plays. The next tap or the stop ends it.
    tap: Option<(SourceId, SourceFrames)>,
    /// Why the last Chop could not be made.
    chop_message: Option<String>,
    transport: Transport,
    /// Redraws the window when a Source's peaks are built in the background.
    egui_ctx: egui::Context,
    /// Why the files of the last import were refused, one message each, and the memory
    /// warning if that import brought it.
    import_messages: Vec<String>,
    /// What went wrong opening or saving the Project, its missing Sources, and the
    /// memory warning if opening brought it.
    project_messages: Vec<String>,
    /// Whether this Project session has warned that its Sources take over 2 GB.
    memory_warned: bool,
    pick_sources: PickSources,
    dialogs: ProjectDialogs,
    /// The log file and what shows it in Finder; `None` when the app has none.
    log_file: Option<(PathBuf, ShowInFinder)>,
    menu_commands: MenuCommands,
    /// The requests of macOS that the app quits, waiting for a reply.
    termination_requests: mpsc::Receiver<TerminationReply>,
    /// The request that the user is being asked about, and the answer to come.
    termination_question: Option<(TerminationReply, SaveChangesAnswer)>,
    /// The user quit or closed the window, and agreed to discard unsaved changes.
    quitting: bool,
}

impl App {
    /// Opens an empty, untitled Project and starts audio on `host` with the settings
    /// stored at `settings_path` (with no path, the defaults, and changes are not
    /// stored). Untitled Projects are kept in `untitled_directory`. `pick_sources` opens
    /// the file dialog of ⌘I and File > Import….
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        untitled_directory: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        Self::open(
            cc,
            host,
            settings_path,
            Project::new(),
            Vec::new(),
            untitled_directory,
            pick_sources,
        )
    }

    /// Opens `project`, whose Sources hold `sources`, as an untitled Project, and starts
    /// playing its Pads on `host`; the other arguments are those of [`App::new`]. A Chop
    /// whose Source has no audio in `sources` stays silent.
    pub fn with_project(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project: Project,
        sources: &SourceAudio,
        untitled_directory: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        let decoded = project
            .sources()
            .iter()
            .filter_map(|source| {
                let audio = sources.get(&source.id)?;
                Some((source.id, s4mpler_media::SourceAudio::from_stereo(audio)))
            })
            .collect();
        let mut app = Self::open(
            cc,
            host,
            settings_path,
            project,
            decoded,
            untitled_directory,
            pick_sources,
        )?;
        app.shown_source = transport::first_source(app.project.project());
        Ok(app)
    }

    /// Opens `project` with the decoded audio of its Sources, `sources`, and starts its
    /// Pads playing on `host`.
    fn open(
        cc: &eframe::CreationContext<'_>,
        host: cpal::Host,
        settings_path: Option<PathBuf>,
        project: Project,
        sources: Vec<(SourceId, s4mpler_media::SourceAudio)>,
        untitled_directory: PathBuf,
        pick_sources: PickSources,
    ) -> anyhow::Result<Self> {
        s4mpler_ui::install(&cc.egui_ctx);
        let untitled = UntitledProjects::new(untitled_directory);
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let mut loaded = BTreeMap::new();
        let audio = AudioOutput::open(&host, &settings, |rate| {
            for (id, audio) in sources {
                let playback = audio.playback_copy(rate);
                loaded.insert(id, LoadedSource::new(audio, playback, &cc.egui_ctx));
            }
            engine_pads_at(&project, &mut loaded, rate)
        })
        .inspect_err(|err| tracing::error!("audio can't start: {err:#}"))?;
        let mut app = Self {
            range: None,
            engine_chops: chops_of(&project),
            engine_settings: settings_of(&project),
            zoom: None,
            snap: true,
            dragged_chop: None,
            tap: None,
            chop_message: None,
            host,
            settings,
            settings_path,
            settings_window: None,
            settings_error: None,
            audio,
            pad_area: PadArea::new(),
            last_written: project.clone(),
            saved: Some(project.clone()),
            patterns: PatternChoice::new(&project),
            song: SongStrip::new(&project),
            status_message: None,
            project: OpenProject::new(project),
            draft: None,
            transport_draft: None,
            swing_draft: None,
            hit_draft: None,
            right_panel: RightPanel::Grid,
            metronome: false,
            quantize: Quantize::Sixteenth,
            project_folder: untitled.new_folder(),
            untitled,
            untitled_restore: None,
            project_located: false,
            recovery_due: None,
            loaded,
            missing: BTreeMap::new(),
            shown_source: None,
            view: View::Play,
            playhead: SourceFrames(0),
            transport: Transport::Stopped,
            egui_ctx: cc.egui_ctx.clone(),
            import_messages: Vec::new(),
            project_messages: Vec::new(),
            memory_warned: false,
            pick_sources,
            dialogs: ProjectDialogs::default(),
            log_file: None,
            menu_commands: MenuCommands::new(&cc.egui_ctx),
            termination_requests: mpsc::channel().1,
            termination_question: None,
            quitting: false,
        };
        app.show_pad_chops(|_| true);
        Ok(app)
    }

    /// Answers File > New, Open…, Save, Save As… and Quit with `dialogs`; without them,
    /// any dialog the app opens panics (see [`ProjectDialogs::default`]).
    #[must_use]
    pub fn with_project_dialogs(mut self, dialogs: ProjectDialogs) -> Self {
        self.dialogs = dialogs;
        self
    }

    /// Answers Help > Show Log in Finder by showing the log file at `path` with
    /// `show_in_finder`; without it, the app says that there is no log file.
    #[must_use]
    pub fn with_log_file(mut self, path: PathBuf, show_in_finder: ShowInFinder) -> Self {
        self.log_file = Some((path, show_in_finder));
        self
    }

    /// Answers `requests`, those of macOS that the app quits, as it answers Quit; without
    /// it, the app gets none.
    #[must_use]
    pub fn with_termination_requests(mut self, requests: mpsc::Receiver<TerminationReply>) -> Self {
        self.termination_requests = requests;
        self
    }

    /// Help > Show Log in Finder: shows the log file selected in Finder, or says in a
    /// message that there is none.
    fn show_log(&mut self) {
        // The answer to an earlier pick may not hold any more.
        self.project_messages
            .retain(|message| message != NO_LOG_FILE);
        match &mut self.log_file {
            Some((path, show_in_finder)) if path.is_file() => show_in_finder(path),
            _ => {
                // The Chop View shows the message. It is not logged: that could create the file.
                self.view = View::Chop;
                self.project_messages.push(NO_LOG_FILE.to_owned());
            }
        }
    }

    /// The open Project.
    pub fn project(&self) -> &Project {
        self.project.project()
    }

    /// Whether the app is closing: the user quit or closed the window and didn't cancel.
    pub fn is_quitting(&self) -> bool {
        self.quitting
    }

    /// Whether the peaks of every loaded Source are built, so every waveform is drawn, and
    /// a frame has seen the threads that built them end, so none of them asks for another
    /// frame.
    pub fn waveforms_ready(&self) -> bool {
        self.loaded
            .values()
            .all(|loaded| loaded.peaks.is_some() && loaded.pending.is_none())
    }

    /// Whether the Source `id` is ready to play: its copy at the output device's rate is
    /// built.
    pub fn is_playable(&self, id: SourceId) -> bool {
        self.loaded
            .get(&id)
            .is_some_and(|loaded| loaded.playback.sample_rate() == self.audio.sample_rate())
    }
}
