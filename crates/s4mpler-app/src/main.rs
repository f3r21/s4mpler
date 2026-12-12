//! The s4mpler app: opens the main window on the default output device.

use s4mpler_app::{
    APP_NAME, App, IMPORT_EXTENSIONS, ProjectDialogs, SaveChanges, default_log_path,
    default_settings_path, default_untitled_directory, install_menu_bar, log_subscriber,
    move_to_trash, show_in_finder, termination_requests, window_size,
};
use s4mpler_project::{PROJECT_EXTENSION, UNTITLED};
use tracing_subscriber::util::SubscriberInitExt as _;

/// The buttons of the offer to restore a recovery copy.
const RESTORE: &str = "Restore";
const DISCARD: &str = "Discard";
/// The buttons of the question whether to save unsaved changes.
const SAVE: &str = "Save";
const DONT_SAVE: &str = "Don't Save";
const CANCEL: &str = "Cancel";

fn main() -> eframe::Result {
    let log_path = default_log_path();
    if let Some(path) = &log_path {
        // Panics only if logging was already set up, and nothing runs before this.
        log_subscriber(path.clone()).init();
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size(window_size()),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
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
                        .set_file_name(format!("{UNTITLED}.{PROJECT_EXTENSION}"))
                        .save_file()
                }),
                offer_restore: Box::new(|name: &str| {
                    // Discard can delete the only copy of the work, so any other answer,
                    // such as a dialog that can't be shown, restores it.
                    let answer = rfd::MessageDialog::new()
                        .set_title("Restore recovery copy")
                        .set_description(format!(
                            "{name} has a recovery copy newer than its last save. Restore it?"
                        ))
                        .set_buttons(rfd::MessageButtons::OkCancelCustom(
                            RESTORE.to_owned(),
                            DISCARD.to_owned(),
                        ))
                        .show();
                    answer != rfd::MessageDialogResult::Custom(DISCARD.to_owned())
                }),
                ask_to_save_changes: Box::new(|name: &str| {
                    let answer = rfd::MessageDialog::new()
                        .set_title(format!("Do you want to save the changes to {name}?"))
                        .set_description("Your changes will be lost if you don't save them.")
                        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                            SAVE.to_owned(),
                            DONT_SAVE.to_owned(),
                            CANCEL.to_owned(),
                        ))
                        .show();
                    match answer {
                        rfd::MessageDialogResult::Custom(label) if label == SAVE => {
                            SaveChanges::Save
                        }
                        rfd::MessageDialogResult::Custom(label) if label == DONT_SAVE => {
                            SaveChanges::DontSave
                        }
                        _ => SaveChanges::Cancel,
                    }
                }),
            };
            let app = App::new(
                cc,
                cpal::default_host(),
                default_settings_path(),
                default_untitled_directory(),
                pick_sources,
            )?
            .with_project_dialogs(dialogs)
            .with_termination_requests(termination_requests(&cc.egui_ctx)?)
            .offer_untitled_restore(Box::new(move_to_trash));
            Ok(Box::new(match log_path {
                Some(path) => app.with_log_file(path, Box::new(show_in_finder)),
                None => app,
            }))
        }),
    )
}
