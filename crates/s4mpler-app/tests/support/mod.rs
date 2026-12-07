//! Seam 4 of ADR-0010: the real app, driven by egui_kittest, playing into a simulated device.

pub mod simulated_device;

use egui_kittest::{Harness, HarnessBuilder};
use s4mpler_app::App;
pub use simulated_device::{BUFFER_FRAMES, SimulatedDevice};

/// The app as it starts, on `device`. Its renderer starts only if the test takes a snapshot.
pub fn start_app(device: &SimulatedDevice) -> Harness<'static, App> {
    start_app_with(Harness::builder(), device)
}

/// The app as it starts, on `device`, with wgpu set up from the start as eframe does,
/// for image snapshots.
pub fn start_app_rendered(device: &SimulatedDevice) -> Harness<'static, App> {
    start_app_with(Harness::builder().wgpu(), device)
}

fn start_app_with(builder: HarnessBuilder<App>, device: &SimulatedDevice) -> Harness<'static, App> {
    let host = device.host();
    let mut harness = builder
        .build_eframe(move |cc| App::new(cc, &host).expect("the app opens the simulated device"));
    harness.run();
    harness
}
