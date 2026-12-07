//! The s4mpler app: the main window, the Play View and the Chop View with the Sources
//! list, importing, Project files, the Pad keys, the Settings window and the audio
//! output.

mod audio;
mod chop_view;
mod editing;
mod engine_mapping;
mod import;
mod menu;
mod output_settings;
mod pad_area;
mod pad_settings;
mod panels;
mod project_files;
mod session;
mod settings;
mod settings_window;
mod transport;
mod window;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use s4mpler_engine::{Pads, StereoBuffer};
use s4mpler_media::{PeakPyramid, PendingPeaks};
use s4mpler_project::{
    Bank, Chop, OpenProject, PadId, PadSettings, Project, SourceFrames, SourceId,
};

use audio::{AudioOutput, OutputChoices};
use engine_mapping::{chops_of, engine_pad, engine_pads};
use menu::MenuCommands;
pub use menu::install_menu_bar;
use pad_area::PadArea;
use project_files::MissingSource;
pub use project_files::{ProjectDialogs, untitled_project_folder};
use settings::Settings;
pub use settings::default_path as default_settings_path;

/// Bytes of Source memory above which the app warns (NFR-5): 2 GB.
const SOURCES_MEMORY_WARNING: u64 = 2_000_000_000;

/// The app's name; the main window carries it as its title.
pub const APP_NAME: &str = "s4mpler";

/// The size the main window opens at: it fits a 1440 × 900 screen under the menu bar,
/// and gives the Play View's large Pads room for a Chop's length and four modes.
pub const WINDOW_SIZE: egui::Vec2 = egui::vec2(1440.0, 860.0);

/// How often the app writes the recovery copy of an open Project, in seconds (M1-AC-24).
const RECOVERY_INTERVAL: f64 = 60.0;

/// The decoded audio of a Project's Sources, each at its Source's own rate.
pub type SourceAudio = HashMap<SourceId, StereoBuffer>;

/// Opens the dialog that picks the files to import and returns them; none when the
/// user cancels.
pub type PickSources = Box<dyn FnMut() -> Vec<PathBuf>>;

/// How far a boundary moves to snap to a zero crossing (M1-AC-08).
const SNAP_DISTANCE: Duration = Duration::from_millis(5);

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

/// What the Zoom was framed on: the shown Source and the selected Pad, if it holds a
/// Chop of that Source.
type FramedOn = (SourceId, Option<PadId>);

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
    view: View,
    /// Where the shown Source plays from.
    playhead: SourceFrames,
    /// The range of the shown Source selected in the Overview or the Zoom, first frame
    /// first; Return or Make Chop turns it into a Chop.
    range: Option<[SourceFrames; 2]>,
    /// The Chop each Pad's audio in the engine was cut for; a Pad without one is absent.
    engine_chops: BTreeMap<PadId, Chop>,
    /// The frames the Zoom shows, and what it was framed on: the shown Source and the
    /// selected Pad if it holds a Chop of it. Another of either frames it anew.
    zoom: Option<(FramedOn, [u64; 2])>,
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
                let playback = audio.playback_copy(rate);
                app.loaded
                    .insert(source.id, LoadedSource::new(audio, playback, &cc.egui_ctx));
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
        let pad_area = PadArea::new(&pads);
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let audio = AudioOutput::open(&host, &pads, &settings)?;
        Ok(Self {
            range: None,
            engine_chops: chops_of(&project),
            zoom: None,
            snap: true,
            dragged_chop: None,
            tap: None,
            chop_message: None,
            host,
            pads,
            settings,
            settings_path,
            settings_window: None,
            settings_error: None,
            audio,
            pad_area,
            last_written: project.clone(),
            project: OpenProject::new(project),
            draft: None,
            project_folder,
            project_located: false,
            recovery_due: None,
            loaded: BTreeMap::new(),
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

    /// Whether the peaks of every loaded Source are built, so every waveform is drawn.
    pub fn waveforms_ready(&self) -> bool {
        self.loaded.values().all(|loaded| loaded.peaks.is_some())
    }

    /// Whether the Source `id` is ready to play: its copy at the output device's rate is
    /// built.
    pub fn is_playable(&self, id: SourceId) -> bool {
        self.loaded
            .get(&id)
            .is_some_and(|loaded| loaded.playback.sample_rate() == self.audio.sample_rate())
    }
}
