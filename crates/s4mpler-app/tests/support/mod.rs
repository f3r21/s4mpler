//! Seam 4 of ADR-0010: the real app, driven by egui_kittest, playing into a simulated device.
//!
//! Engine processing runs under `assert_no_alloc` in tests (ADR-0005): with the
//! allocator below, a heap allocation or deallocation inside it aborts the test binary.

pub mod simulated_device;
#[path = "../../../s4mpler-engine/tests/support/wav.rs"]
pub mod wav;

use egui_kittest::{Harness, HarnessBuilder};
use s4mpler_app::{App, SourceAudio, WINDOW_SIZE};
use s4mpler_project::Project;
pub use simulated_device::{BUFFER_FRAMES, SimulatedDevice};

#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// The app as it starts, on `device`. Its renderer starts only if the test takes a snapshot.
pub fn start_app(device: &SimulatedDevice) -> Harness<'static, App> {
    let host = device.host();
    start_app_with(Harness::builder(), move |cc| App::new(cc, &host))
}

/// The app as it starts, on `device`, with wgpu set up from the start as eframe does,
/// for image snapshots.
pub fn start_app_rendered(device: &SimulatedDevice) -> Harness<'static, App> {
    let host = device.host();
    start_app_with(Harness::builder().wgpu(), move |cc| App::new(cc, &host))
}

/// The app opened with `project`, whose Sources hold `sources`, on `device`.
pub fn start_app_with_project(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let host = device.host();
    start_app_with(Harness::builder(), move |cc| {
        App::with_project(cc, &host, &project, &sources)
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
        App::with_project(cc, &host, &project, &sources)
    })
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
