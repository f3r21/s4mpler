//! The s4mpler app: opens the main window on the default output device.

use std::time::{SystemTime, UNIX_EPOCH};

use s4mpler_app::{APP_NAME, App, WINDOW_SIZE, default_settings_path, install_menu_bar};

fn main() -> eframe::Result {
    // Until Projects can be saved (#40), each run keeps its Project in a new folder
    // under the temporary directory.
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let project_folder = std::env::temp_dir()
        .join(APP_NAME)
        .join(format!("Untitled {started}.s4mpler"));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size(WINDOW_SIZE),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            // The menu bar must live as long as the app, so it is leaked on purpose.
            std::mem::forget(install_menu_bar()?);
            let pick_sources = Box::new(|| {
                rfd::FileDialog::new()
                    .set_title("Import Sources")
                    .add_filter("WAV", &["wav", "wave"])
                    .pick_files()
                    .unwrap_or_default()
            });
            Ok(Box::new(App::new(
                cc,
                cpal::default_host(),
                default_settings_path(),
                project_folder,
                pick_sources,
            )?))
        }),
    )
}
