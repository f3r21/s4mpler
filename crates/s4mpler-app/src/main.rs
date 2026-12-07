//! The s4mpler app: opens the main window on the default output device.

use s4mpler_app::{APP_NAME, App, WINDOW_SIZE};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size(WINDOW_SIZE),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, &cpal::default_host())?))),
    )
}
