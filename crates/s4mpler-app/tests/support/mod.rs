//! Seam 4 of ADR-0010: the real app, driven by egui_kittest, playing into a simulated device.
//!
//! Engine processing runs under `assert_no_alloc` in tests (ADR-0005): with the
//! allocator below, a heap allocation or deallocation inside it aborts the test binary.

// Each test binary uses its own part of the support.
#![allow(dead_code, unused_imports)]

pub mod simulated_device;
#[path = "../../../s4mpler-engine/tests/support/wav.rs"]
pub mod wav;

use std::path::{Path, PathBuf};

use egui_kittest::{Harness, HarnessBuilder};
use s4mpler_app::{App, ProjectDialogs, SourceAudio, WINDOW_SIZE};
use s4mpler_project::Project;
pub use simulated_device::{BUFFER_FRAMES, SimulatedDevice};

#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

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

/// The app as it starts, on `device`, with wgpu set up from the start as eframe does,
/// for image snapshots.
pub fn start_app_rendered(device: &SimulatedDevice) -> Harness<'static, App> {
    let host = device.host();
    start_app_with(Harness::builder().wgpu(), move |cc| {
        App::new(cc, host, None, never_written_folder(), Box::new(Vec::new))
    })
}

/// The app as it starts, on `device`, with its Project in `project_folder`; the file
/// dialog of ⌘I picks `picked` every time it opens.
pub fn start_app_in(
    device: &SimulatedDevice,
    project_folder: &Path,
    picked: Vec<PathBuf>,
) -> Harness<'static, App> {
    let host = device.host();
    let project_folder = project_folder.to_owned();
    start_app_with(Harness::builder(), move |cc| {
        App::new(
            cc,
            host,
            None,
            project_folder,
            Box::new(move || picked.clone()),
        )
    })
}

/// The app as [`start_app_in`] starts it, with `dialogs` answering New, Open, Save and
/// Save As.
pub fn start_app_with_dialogs(
    device: &SimulatedDevice,
    project_folder: &Path,
    picked: Vec<PathBuf>,
    dialogs: ProjectDialogs,
) -> Harness<'static, App> {
    let host = device.host();
    let project_folder = project_folder.to_owned();
    start_app_with(Harness::builder(), move |cc| {
        App::new(
            cc,
            host,
            None,
            project_folder,
            Box::new(move || picked.clone()),
        )
        .map(|app| app.with_project_dialogs(dialogs))
    })
}

/// The app opened with `project`, whose Sources hold `sources`, on `device`.
pub fn start_app_with_project(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let host = device.host();
    start_app_with(Harness::builder(), move |cc| {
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
    start_app_with(Harness::builder().wgpu(), move |cc| {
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

/// A Project folder for tests that import nothing: the app writes into its Project
/// folder only when a Source is imported.
fn never_written_folder() -> PathBuf {
    std::env::temp_dir().join("s4mpler-tests-never-written.s4mpler")
}

fn start_app_with(
    builder: HarnessBuilder<App>,
    open: impl FnOnce(&eframe::CreationContext<'_>) -> anyhow::Result<App> + 'static,
) -> Harness<'static, App> {
    let mut harness = builder
        .with_size(WINDOW_SIZE)
        .build_eframe(move |cc| open(cc).expect("the app opens the simulated device"));
    harness.run();
    harness
}
