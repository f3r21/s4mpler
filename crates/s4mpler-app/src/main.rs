//! The s4mpler app: opens the main window on the default output device.

use s4mpler_app::{
    APP_NAME, App, IMPORT_EXTENSIONS, ProjectDialogs, WINDOW_SIZE, default_settings_path,
    install_menu_bar, untitled_project_folder,
};

fn main() -> eframe::Result {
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
                    .add_filter("Audio", IMPORT_EXTENSIONS)
                    .pick_files()
                    .unwrap_or_default()
            });
            let dialogs = ProjectDialogs {
                pick_project: Box::new(|| {
                    rfd::FileDialog::new()
                        .set_title("Open Project")
                        .pick_folder()
                }),
                pick_save_location: Box::new(|| {
                    rfd::FileDialog::new()
                        .set_title("Save Project")
                        .set_file_name("Untitled.s4mpler")
                        .save_file()
                }),
                offer_restore: Box::new(|name: &str| {
                    rfd::MessageDialog::new()
                        .set_title("Restore recovery copy")
                        .set_description(format!(
                            "{name} has a recovery copy newer than its last save. Restore it?"
                        ))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                }),
            };
            Ok(Box::new(
                App::new(
                    cc,
                    cpal::default_host(),
                    default_settings_path(),
                    untitled_project_folder(),
                    pick_sources,
                )?
                .with_project_dialogs(dialogs),
            ))
        }),
    )
}
