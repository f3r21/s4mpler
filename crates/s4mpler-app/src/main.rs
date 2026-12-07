//! The s4mpler app: opens the main window on the default output device.

use s4mpler_app::{APP_NAME, App};

fn main() -> eframe::Result {
    eframe::run_native(
        APP_NAME,
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(App::new(cc, &cpal::default_host())?))),
    )
}
