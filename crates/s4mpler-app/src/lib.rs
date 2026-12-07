//! The s4mpler app: the main window, the Play View and the Chop View with the Sources
//! list, importing, Project files, the Pad keys, the Settings window and the audio
//! output.

mod audio;
mod chop_view;
mod import;
mod menu;
mod pad_area;
mod pad_settings;
mod project_files;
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
    Button, Choice, ChopEdge, EdgeDrag, Glyph, KeyCap, PadSize, Readout, Segmented, SourceItem,
    SourceItemState,
};

use audio::{AudioOutput, OutputChoices, PadCommand, SourcePlayback};
use chop_view::{ChopViewState, ShownSource, SourceWaveform};
pub use menu::install_menu_bar;
use menu::{MenuCommand, MenuCommands};
use pad_area::PadArea;
use project_files::MissingSource;
pub use project_files::{ProjectDialogs, untitled_project_folder};
use settings::Settings;
pub use settings::default_path as default_settings_path;
use settings_window::Change;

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

    /// Replaces the open Project with `project`, kept in `folder`, with an empty history,
    /// reads its Sources and restarts audio with its Pads. A Source that can't be played
    /// is marked missing and named in a message, and its Chops stay silent.
    fn replace_project(&mut self, project: Project, folder: PathBuf, located: bool) {
        self.loaded.clear();
        self.missing.clear();
        self.import_messages.clear();
        self.project_messages.clear();
        let rate = self.audio.sample_rate();
        let mut sources = SourceAudio::new();
        for source in project.sources() {
            match project_files::load_source(&folder, source) {
                Ok(audio) => {
                    let own_rate = SampleRate::from_hz(audio.sample_rate());
                    sources.insert(source.id, audio.playback_copy(own_rate));
                    self.loaded
                        .insert(source.id, LoadedSource::new(audio, rate, &self.egui_ctx));
                }
                Err(missing) => {
                    let message = missing.message(source);
                    tracing::warn!("{message}");
                    self.project_messages.push(message);
                    self.missing.insert(source.id, missing);
                }
            }
        }
        self.memory_warned = false;
        if let Some(warning) = self.memory_warning() {
            self.project_messages.push(warning);
        }
        self.pads = engine_pads(&project, &sources);
        self.engine_chops = chops_of(&project);
        self.pad_area = PadArea::new(&self.pads);
        self.draft = None;
        match AudioOutput::open(&self.host, &self.pads, &self.settings) {
            Ok(audio) => self.audio = audio,
            Err(err) => {
                tracing::error!("audio restart failed: {err:#}");
                self.project_messages.push(format!(
                    "{} can't play the Project: {err:#}.",
                    self.audio.config().device
                ));
            }
        }
        self.shown_source = project.sources().first().map(|source| source.id);
        // The new audio output plays no Source.
        self.transport = Transport::Stopped;
        self.playhead = SourceFrames(0);
        self.range = None;
        self.tap = None;
        self.chop_message = None;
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
    /// recovery copy when that is newer than its `project.json`, and shows the Chop View.
    fn open_project(&mut self) {
        let Some(folder) = (self.dialogs.pick_project)() else {
            return;
        };
        // The Chop View lists the Sources and what went wrong opening them.
        self.view = View::Chop;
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
    /// imported in the Chop View. Each refused file leaves a message under the Sources
    /// list; the Project keeps the others.
    fn import(&mut self, paths: &[PathBuf]) {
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
                        .insert(id, LoadedSource::new(imported.audio, rate, &self.egui_ctx));
                    self.show_source(id);
                }
                Err(message) => {
                    tracing::warn!("{message}");
                    self.import_messages.push(message);
                }
            }
        }
        if let Some(warning) = self.memory_warning() {
            self.import_messages.push(warning);
        }
    }

    /// The warning that the Sources take over 2 GB of memory (M1-AC-26), the first time
    /// they do in this Project session.
    fn memory_warning(&mut self) -> Option<String> {
        let bytes = self.sources_memory();
        if bytes <= SOURCES_MEMORY_WARNING || self.memory_warned {
            return None;
        }
        self.memory_warned = true;
        let message = format!(
            "The Sources of this Project take {:.2} GB of memory, over 2 GB; \
             the Mac may run short of memory.",
            bytes as f64 / 1e9
        );
        tracing::warn!("{message}");
        Some(message)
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
            self.play_project_chops();
        }
    }

    /// Gives the engine, and the Pads as they show, the audio of every Pad whose Chop
    /// changed since the engine last got one, after an edit, an undo or a redo. A Chop
    /// whose Source has no audio stays silent.
    ///
    /// Each changed Chop is cut from its Source here, converted and swapped into the
    /// running engine without stopping audio (ADR-0005); `self.pads` keeps it for the
    /// next audio restart.
    fn play_project_chops(&mut self) {
        for pad in PadId::all() {
            let chop = self.project.project().pad(pad).chop;
            if self.engine_chops.get(&pad).copied() == chop {
                continue;
            }
            let audio = chop.and_then(|chop| {
                let loaded = self.loaded.get(&chop.source)?;
                loaded.audio.stereo_range(chop.start.0, chop.end.0)
            });
            match chop {
                Some(chop) => self.engine_chops.insert(pad, chop),
                None => self.engine_chops.remove(&pad),
            };
            self.pad_area.set_chop(pad, audio.as_ref());
            self.audio.set_chop(engine_pad(pad), audio.as_ref());
            self.pads[engine_pad(pad)].chop = audio;
        }
    }

    /// `frame` of `source` moved to the nearest zero crossing within 5 ms while Snap is
    /// on (M1-AC-08); where it is when Snap is off or there is no crossing that near.
    fn snap(&self, source: SourceId, frame: SourceFrames) -> SourceFrames {
        let Some(loaded) = self.loaded.get(&source).filter(|_| self.snap) else {
            return frame;
        };
        let within = SNAP_DISTANCE.as_secs_f64() * f64::from(loaded.audio.sample_rate());
        loaded
            .audio
            .nearest_zero_crossing(frame.0, within.round() as u64)
            .map_or(frame, SourceFrames)
    }

    /// The frames the Zoom shows: as last zoomed or scrolled, or framed anew on the
    /// selected Chop when the shown Source or the selected Pad changed.
    fn zoom_view(&mut self) -> Option<[u64; 2]> {
        let id = self.shown_source?;
        let project = self.project.project();
        let length = project.source(id)?.length;
        let pad = self.pad_area.selected();
        let chop = project.pad(pad).chop.filter(|chop| chop.source == id);
        let framed_on = (id, chop.map(|_| pad));
        match self.zoom {
            Some((on, view)) if on == framed_on => Some(view),
            _ => {
                let view = chop_view::framing(chop, length);
                self.zoom = Some((framed_on, view));
                Some(view)
            }
        }
    }

    /// Moves the selected Chop's edge with its tab: snapped, kept inside the Source and
    /// on its side of the other edge, shown while dragged, and one edit when dropped.
    fn drag_edge(&mut self, drag: EdgeDrag) {
        let pad = self.pad_area.selected();
        let project = self.project.project();
        let Some(chop) = project.pad(pad).chop else {
            return;
        };
        let Some(length) = project.source(chop.source).map(|source| source.length.0) else {
            return;
        };
        let frame = self.snap(chop.source, SourceFrames(drag.frame)).0;
        let moved = match drag.edge {
            ChopEdge::Start => Chop {
                start: SourceFrames(frame.min(chop.end.0 - 1)),
                ..chop
            },
            ChopEdge::End => Chop {
                end: SourceFrames(frame.clamp(chop.start.0 + 1, length)),
                ..chop
            },
        };
        if !drag.done {
            self.dragged_chop = Some((pad, moved));
            return;
        }
        self.dragged_chop = None;
        if moved != chop {
            self.project
                .apply(Edit::SetChopBoundaries {
                    pad,
                    start: moved.start,
                    end: moved.end,
                })
                .expect("the moved edges lie inside the Source, start before end");
            self.play_project_chops();
        }
    }

    /// Return or Make Chop in the Chop View: turns the selected range of the shown Source,
    /// its edges snapped, into a Chop on the Pad the assignment rule gives, and selects
    /// that Pad. When all 64 Pads hold Chops, the Project stays unchanged and a message
    /// says why.
    fn make_chop(&mut self) {
        let (Some(source), Some([start, end])) = (self.shown_source, self.range) else {
            return;
        };
        if start >= end {
            return;
        }
        let snapped = [self.snap(source, start), self.snap(source, end)];
        // Two edges that snap onto one crossing keep where they were placed.
        let [start, end] = if snapped[0] < snapped[1] {
            snapped
        } else {
            [start, end]
        };
        if self.create_chop(Chop { source, start, end }) {
            self.range = None;
        }
    }

    /// Creates `chop` as one undoable edit on the Pad the assignment rule gives, selects
    /// that Pad, so the next Chop lands on the next empty Pad, and plays it. When all 64
    /// Pads hold Chops, the Project stays unchanged, a message says why, and this returns
    /// `false`.
    fn create_chop(&mut self, chop: Chop) -> bool {
        let (selected, bank) = (self.pad_area.selected(), self.pad_area.bank());
        let pad = self.project.project().pad_for_new_chop(selected, bank);
        match self.project.apply(Edit::CreateChop {
            chop,
            selected,
            bank,
        }) {
            Ok(()) => {
                self.chop_message = None;
                if let Some(pad) = pad {
                    self.pad_area.select(pad);
                }
                self.play_project_chops();
                true
            }
            Err(err) => {
                let message = format!("The Chop can't be made: {err}.");
                tracing::warn!("{message}");
                self.chop_message = Some(message);
                false
            }
        }
    }

    /// T or Tap Chop while the shown Source plays (M1-AC-09): ends the open Chop at the
    /// playhead and starts the next there; the first tap only starts one. Taps snap like
    /// manual boundaries.
    fn tap(&mut self) {
        let Some(source) = self
            .shown_source
            .filter(|_| self.transport == Transport::Playing)
        else {
            return;
        };
        self.end_tapped_chop(self.playhead);
        self.tap = Some((source, self.snap(source, self.playhead)));
    }

    /// Ends the open Chop of Tap Chopping at `end`, snapped, as a Chop of its own: one
    /// undoable edit. A Chop that would not end after it starts, as after the playhead was
    /// moved back, is not made.
    fn end_tapped_chop(&mut self, end: SourceFrames) {
        let Some((source, start)) = self.tap.take() else {
            return;
        };
        let end = self.snap(source, end);
        if start < end {
            self.create_chop(Chop { source, start, end });
        }
    }

    /// Moves the Chop and Pad Settings of `from` to `to`, or swaps the two Pads when `to`
    /// holds a Chop, as one undoable edit (M1-AC-31), and plays the result. The selection
    /// follows the Chop of `from`.
    fn move_pad(&mut self, from: PadId, to: PadId) {
        if from == to {
            return;
        }
        self.project
            .apply(Edit::MovePad { from, to })
            .expect("any two Pads can swap");
        if self.pad_area.selected() == from {
            self.pad_area.select(to);
        }
        self.draft = None;
        self.play_project_settings();
        self.play_project_chops();
    }

    /// Delete Chop in the Selected Chop panel: removes the Chop of `pad` as one undoable
    /// edit; the Pad keeps its Pad Settings.
    fn delete_chop(&mut self, pad: PadId) {
        if self.project.apply(Edit::DeleteChop { pad }).is_ok() {
            self.play_project_chops();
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
            self.range = None;
            self.tap = None;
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
                // Stopping, or playing to the Source's end, ends the last tapped Chop.
                self.end_tapped_chop(self.playhead);
            }
        }
        if self.transport != Transport::Stopped {
            ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
    }

    /// The toolbar: the wordmark, the view switch and, in the Chop View, the transport,
    /// the playhead's time, Tap Chop and Snap.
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
                let snap = ui
                    .add(Button::new("SNAP").latched(self.snap))
                    .on_hover_text(
                        "Snap to zero crossing · moves edges to the nearest zero crossing \
                         within 5 ms",
                    );
                if snap.clicked() {
                    self.snap = !self.snap;
                }
                let playing = self.transport == Transport::Playing;
                let tap = Button::new("TAP CHOP").shortcut("T").enabled(playing);
                if ui.add(tap).clicked() {
                    self.tap();
                }
                // As wide as its text, so it sits at the right of the toolbar.
                let shown = tokens
                    .text
                    .value
                    .job(&format!("{time}{length}"), kit.colors.text);
                let width = ui.fonts_mut(|fonts| fonts.layout_job(shown)).size().x;
                let size = egui::vec2(width + 2.0 * tokens.space.s2, tokens.size.control_h);
                ui.add_sized(size, Readout::new("Playhead", time).suffix(length));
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
                clicked = Some(source.id);
            }
        }
        for message in self
            .project_messages
            .iter()
            .chain(&self.import_messages)
            .chain(&self.chop_message)
        {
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
        self.audio.drop_released();
        self.convert_sources_to(self.audio.sample_rate());
        for loaded in self.loaded.values_mut() {
            loaded.collect_peaks();
        }
        // A text field takes every key, its own undo included; a focused control takes
        // the arrows.
        let typing = ui.ctx().text_edit_focused();
        let control_focused = ui.ctx().memory(|memory| memory.focused().is_some());
        let mut menu_commands: Vec<MenuCommand> = self.menu_commands.pending().collect();
        menu_commands.extend(ui.input_mut(key_commands));
        if !typing {
            menu_commands.extend(ui.input_mut(undo_keys));
        }
        for command in menu_commands {
            match command {
                MenuCommand::OpenSettings => self.open_settings(),
                MenuCommand::Import => {
                    let picked = (self.pick_sources)();
                    self.import(&picked);
                }
                MenuCommand::New => self.new_project(),
                MenuCommand::Open => self.open_project(),
                MenuCommand::Save => self.save_project(),
                MenuCommand::SaveAs => self.save_project_as(),
                MenuCommand::Undo => self.undo_or_redo(false),
                MenuCommand::Redo => self.undo_or_redo(true),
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

        if !typing && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            // Tab switches the view rather than moving keyboard focus.
            ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            self.view = match self.view {
                View::Chop => View::Play,
                View::Play => View::Chop,
            };
        }
        if self.view == View::Chop
            && !typing
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            self.toggle_source();
        }
        if self.view == View::Chop
            && !typing
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            self.make_chop();
        }
        self.follow_playback(&ctx);
        // After following playback, so the tap lands where the Source has played to.
        if self.view == View::Chop
            && !typing
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::T))
        {
            self.tap();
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
        let mut moved = None;
        egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| match self.view {
                View::Play => {
                    // The Pad area on the left half, the Pad Settings of the selected Pad
                    // on the right.
                    let width = (ui.available_width() - tokens.space.s6) / 2.0;
                    let column = egui::Layout::top_down(egui::Align::LEFT);
                    ui.horizontal_top(|ui| {
                        let size = egui::vec2(width, ui.available_height());
                        ui.allocate_ui_with_layout(size, column, |ui| {
                            ui.set_width(width);
                            let pads =
                                self.pad_area
                                    .show(ui, self.project.project(), PadSize::Large);
                            commands.extend(pads.commands);
                            moved = pads.moved;
                        });
                        ui.add_space(tokens.space.s6 - ui.spacing().item_spacing.x);
                        ui.allocate_ui_with_layout(size, column, |ui| {
                            ui.set_width(width);
                            self.pad_settings(ui);
                        });
                    });
                }
                View::Chop => {
                    let zoom_view = self.zoom_view();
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
                        range: self.range,
                        zoom: zoom_view.unwrap_or_default(),
                        dragged: self.dragged_chop,
                    };
                    let input = chop_view::show(ui, &state, &mut self.pad_area);
                    commands.extend(input.commands);
                    moved = input.moved;
                    if let Some(pad) = input.delete_chop {
                        self.delete_chop(pad);
                        ui.ctx().request_repaint();
                    }
                    if let Some(pad) = input.select {
                        self.pad_area.select(pad);
                        ui.ctx().request_repaint();
                    }
                    if let Some(range) = input.range {
                        self.range = Some(range);
                        ui.ctx().request_repaint();
                    }
                    if input.make_chop {
                        self.make_chop();
                        ui.ctx().request_repaint();
                    }
                    if let (Some(view), Some((on, _))) = (input.zoom, self.zoom) {
                        self.zoom = Some((on, view));
                        ui.ctx().request_repaint();
                    }
                    if let Some(drag) = input.edge {
                        self.drag_edge(drag);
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
        if let Some((from, to)) = moved {
            self.move_pad(from, to);
            ui.ctx().request_repaint();
        }
        self.show_settings(ui.ctx());
    }
}

/// The menu commands whose shortcuts were pressed in the window this frame. The menu
/// bar takes them first in the real app; this lets the app answer them without it, as
/// in tests. ⇧⌘S is matched before ⌘S, which would also match it.
fn key_commands(input: &mut egui::InputState) -> Vec<MenuCommand> {
    let command = egui::Modifiers::COMMAND;
    [
        (command, egui::Key::Comma, MenuCommand::OpenSettings),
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

/// The undo and redo commands of the keys pressed this frame, taken out of `input`: the
/// native menu's accelerators take them in the app, egui gets them in tests.
fn undo_keys(input: &mut egui::InputState) -> Vec<MenuCommand> {
    let command = egui::Modifiers::COMMAND;
    // ⇧⌘Z first: matching ignores an extra ⇧.
    [
        (command | egui::Modifiers::SHIFT, MenuCommand::Redo),
        (command, MenuCommand::Undo),
    ]
    .into_iter()
    .filter(|&(modifiers, _)| input.consume_key(modifiers, egui::Key::Z))
    .map(|(_, command)| command)
    .collect()
}

/// The Chop of each Pad of `project` that holds one.
fn chops_of(project: &Project) -> BTreeMap<PadId, Chop> {
    PadId::all()
        .filter_map(|pad| Some((pad, project.pad(pad).chop?)))
        .collect()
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
