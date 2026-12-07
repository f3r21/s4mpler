//! The s4mpler app: opens the main window with its menu bar, on the output device of
//! the stored settings.

use s4mpler_app::{APP_NAME, App, default_settings_path};

fn main() -> eframe::Result {
    eframe::run_native(
        APP_NAME,
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            let app = App::new(cc, cpal::default_host(), default_settings_path())?;
            Ok(Box::new(app.with_menu_bar(&cc.egui_ctx)?))
        }),
    )
}
