//! Seam 4 of ADR-0010: the real app, driven by egui_kittest, playing into a simulated device.
//!
//! The app's audio callbacks, as the simulated device runs them, and engine processing run
//! under `assert_no_alloc` in tests (ADR-0005): with the allocator below, a heap allocation
//! or deallocation inside them aborts the test binary.

// Each test binary uses its own part of the support.
#![allow(dead_code, unused_imports)]

pub mod simulated_device;
#[path = "../../../s4mpler-engine/tests/support/wav.rs"]
pub mod wav;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::{Harness, HarnessBuilder};
use s4mpler_app::{
    App, MoveToTrash, ProjectDialogs, ShowInFinder, SourceAudio, TerminationReply, window_size,
};
use s4mpler_engine::test_sound;
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
pub use simulated_device::{BUFFER_FRAMES, SimulatedDevice};

#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// What the app multiplies a Pad's gain by when a key or a click plays it: velocity 100
/// of 127 is (100 / 127)², about −4.2 dB (#79).
pub const PLAYED_GAIN: f32 = 0.620_001_24;

/// `played`, captured while keys or clicks played Pads, as it would sound at velocity
/// 127: with [`PLAYED_GAIN`] taken out, so it compares with the Chops and the goldens.
pub fn at_full_velocity(played: &[[f32; 2]]) -> Vec<[f32; 2]> {
    played
        .iter()
        .map(|frame| frame.map(|sample| sample / PLAYED_GAIN))
        .collect()
}

/// The app as it starts, on `device`, with the default settings. Its renderer starts
/// only if the test takes a snapshot.
pub fn start_app(device: &SimulatedDevice) -> Harness<'static, App> {
    start_app_on(device.host(), None)
}

/// The app as it starts, on `host`, with the settings stored at `settings`, or the
/// defaults (not stored) when it is `None`.
pub fn start_app_on(host: cpal::Host, settings: Option<PathBuf>) -> Harness<'static, App> {
    start_app_with(Harness::builder(), move |cc| {
        App::new(
            cc,
            host,
            settings,
            never_written_folder(),
            Box::new(Vec::new),
        )
    })
}

/// A Project whose one Source is the M0 test sound, 250 ms at 48 kHz, with a Chop of the
/// whole of it on Pad A1, and the Source's audio: what M0's tests press `1` to hear, now
/// that no sound is loaded outside the Project.
pub fn test_sound_project() -> (Project, SourceAudio) {
    let audio = test_sound();
    let id = SourceId(0);
    let length = SourceFrames(audio.frames().len() as u64);
    let mut project = OpenProject::new(Project::new());
    project
        .apply(Edit::AddSource(Source {
            id,
            file_name: "test sound.wav".to_owned(),
            content_hash: ContentHash("test sound".to_owned()),
            sample_rate: audio.sample_rate().hz(),
            channels: Channels::Stereo,
            length,
        }))
        .expect("the Source is new");
    let a1 = PadId::new(Bank::A, 1).expect("1 is a Pad number");
    project
        .apply(Edit::CreateChop {
            chop: Chop {
                source: id,
                start: SourceFrames(0),
                end: length,
            },
            selected: a1,
            bank: Bank::A,
        })
        .expect("Pad A1 is empty");
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

/// The app opened with [`test_sound_project`] on `host`, with the settings stored at
/// `settings`, or the defaults (not stored) when it is `None`.
pub fn start_app_with_test_sound_on(
    host: cpal::Host,
    settings: Option<PathBuf>,
) -> Harness<'static, App> {
    let (project, sources) = test_sound_project();
    start_app_with(Harness::builder(), move |cc| {
        App::with_project(
            cc,
            host,
            settings,
            project,
            &sources,
            never_written_folder(),
            Box::new(Vec::new),
        )
    })
}

/// [`start_app_with_test_sound_on`] on `device` with the default settings.
pub fn start_app_with_test_sound(device: &SimulatedDevice) -> Harness<'static, App> {
    start_app_with_test_sound_on(device.host(), None)
}

/// The app as it starts, on `device`, with wgpu set up from the start as eframe does,
/// for image snapshots.
pub fn start_app_rendered(device: &SimulatedDevice) -> Harness<'static, App> {
    let host = device.host();
    // No synthetic cursor: a snapshot shows the window, not where the test last clicked.
    start_app_with(
        Harness::builder().wgpu().with_render_cursor(false),
        move |cc| App::new(cc, host, None, never_written_folder(), Box::new(Vec::new)),
    )
}

/// The app as it starts, on `device`, keeping untitled Projects in `untitled`; the file
/// dialog of ⌘I picks `picked` every time it opens.
pub fn start_app_in(
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
) -> Harness<'static, App> {
    start_app_in_with(Harness::builder(), device, untitled, picked)
}

/// [`start_app_in`] drawing a box for a character no bundled font has, as the shipped
/// app does (egui's default), where egui_kittest panics by default.
pub fn start_app_in_drawing_missing_glyphs(
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
) -> Harness<'static, App> {
    let builder = Harness::builder().allow_missing_glyphs();
    start_app_in_with(builder, device, untitled, picked)
}

fn start_app_in_with(
    builder: HarnessBuilder<App>,
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
) -> Harness<'static, App> {
    let host = device.host();
    let untitled = untitled.to_owned();
    start_app_with(builder, move |cc| {
        App::new(cc, host, None, untitled, Box::new(move || picked.clone()))
    })
}

/// The app as [`start_app_in`] starts it, with `dialogs` answering New, Open, Save, Save
/// As and, as the shipped app does on launch, the offer to restore an untitled Project.
/// `move_to_trash` stands in for the user's Trash.
pub fn start_app_with_dialogs(
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
    dialogs: impl FnOnce(&egui::Context) -> ProjectDialogs + 'static,
    move_to_trash: MoveToTrash,
) -> Harness<'static, App> {
    let (_, no_requests) = mpsc::channel();
    start_app_with_termination_requests(
        device,
        untitled,
        picked,
        dialogs,
        move_to_trash,
        no_requests,
    )
}

/// [`start_app_with_dialogs`] with `requests` standing in for those of macOS that the app
/// quits: Quit in the Dock menu, logout, restart and shutdown.
pub fn start_app_with_termination_requests(
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
    dialogs: impl FnOnce(&egui::Context) -> ProjectDialogs + 'static,
    move_to_trash: MoveToTrash,
    requests: mpsc::Receiver<TerminationReply>,
) -> Harness<'static, App> {
    let host = device.host();
    let untitled = untitled.to_owned();
    start_app_with(Harness::builder(), move |cc| {
        App::new(cc, host, None, untitled, Box::new(move || picked.clone())).map(|app| {
            app.with_project_dialogs(dialogs(&cc.egui_ctx))
                .offer_untitled_restore(move_to_trash)
                .with_termination_requests(requests)
        })
    })
}

/// The app as it starts, on `device`, with its log file at `log`; `show_in_finder` stands
/// in for Finder.
pub fn start_app_with_log(
    device: &SimulatedDevice,
    log: &Path,
    show_in_finder: ShowInFinder,
) -> Harness<'static, App> {
    let host = device.host();
    let log = log.to_owned();
    start_app_with(Harness::builder(), move |cc| {
        App::new(cc, host, None, never_written_folder(), Box::new(Vec::new))
            .map(|app| app.with_log_file(log, show_in_finder))
    })
}

/// The app opened with `project`, whose Sources hold `sources`, on `device`.
pub fn start_app_with_project(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let mut harness = start_app_with_project_before_peaks(device, project, sources);
    wait_for_waveforms(&mut harness);
    harness
}

/// [`start_app_with_project`] without the wait for the peaks, for a test that needs the
/// app before they are built. They may be built at any time from then on, so such a test
/// moves the app on with `Harness::step`: late peaks can take `Harness::run` past its
/// step limit.
pub fn start_app_with_project_before_peaks(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let host = device.host();
    build_app(Harness::builder(), move |cc| {
        App::with_project(
            cc,
            host,
            None,
            project,
            &sources,
            never_written_folder(),
            Box::new(Vec::new),
        )
    })
}

/// [`start_app_with_project`] with wgpu set up from the start, for image snapshots.
pub fn start_app_with_project_rendered(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let host = device.host();
    // No synthetic cursor: a snapshot shows the window, not where the test last clicked.
    start_app_with(
        Harness::builder().wgpu().with_render_cursor(false),
        move |cc| {
            App::with_project(
                cc,
                host,
                None,
                project,
                &sources,
                never_written_folder(),
                Box::new(Vec::new),
            )
        },
    )
}

/// Steps the app until it has built the peaks of every Source and their threads have
/// ended. Each peak thread asks for a repaint after its peaks are ready to take, and one
/// that does so during a later `Harness::run` can take it past its step limit (#60, #63,
/// #207).
fn wait_for_waveforms(harness: &mut Harness<'static, App>) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !harness.state().waveforms_ready() {
        assert!(Instant::now() < deadline, "the peaks are built within 30 s");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run();
}

/// A directory of untitled Projects for tests that import nothing: the app writes into
/// its Project folder only when a Source is imported.
fn never_written_folder() -> PathBuf {
    std::env::temp_dir().join("s4mpler-tests-never-written")
}

/// A file dropped on the window, as eframe hands it to egui.
#[derive(Debug)]
pub struct Dropped(pub PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|err| err.to_string())
    }
}

/// Shows the Play View with ⌘1.
pub fn show_play_view(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num1);
    harness.run();
}

/// Switches the Play View's right panel, which starts with the Grid, to the Pad Settings.
pub fn show_pad_settings(harness: &mut Harness<'static, App>) {
    harness.key_press(egui::Key::G);
    harness.run();
}

/// Shows the Chop View with ⌘2.
pub fn show_chop_view(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num2);
    harness.run();
}

/// The folders of the untitled Projects kept in `directory`, by name: oldest first.
pub fn untitled_folders(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .map(|entry| entry.expect("the directory is readable").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// The folder of the only untitled Project kept in `directory`.
pub fn untitled_folder(directory: &Path) -> PathBuf {
    let mut folders = untitled_folders(directory);
    assert_eq!(folders.len(), 1, "one untitled Project: {folders:?}");
    folders.remove(0)
}

/// The app `open` opens, once the peaks of every Source are built.
fn start_app_with(
    builder: HarnessBuilder<App>,
    open: impl FnOnce(&eframe::CreationContext<'_>) -> anyhow::Result<App> + 'static,
) -> Harness<'static, App> {
    let mut harness = build_app(builder, open);
    wait_for_waveforms(&mut harness);
    harness
}

fn build_app(
    builder: HarnessBuilder<App>,
    open: impl FnOnce(&eframe::CreationContext<'_>) -> anyhow::Result<App> + 'static,
) -> Harness<'static, App> {
    builder
        .with_size(window_size())
        .build_eframe(move |cc| open(cc).expect("the app opens the simulated device"))
}
