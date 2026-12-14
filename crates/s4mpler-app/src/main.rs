//! The s4mpler app: opens the main window on the default output device.

use s4mpler_app::{
    APP_NAME, App, IMPORT_EXTENSIONS, ProjectDialogs, SaveChanges, default_log_path,
    default_settings_path, default_untitled_directory, install_menu_bar, log_subscriber,
    move_to_trash, show_in_finder, termination_requests, window_min_size, window_size,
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
/// What that question adds under its title.
const SAVE_DESCRIPTION: &str = "Your changes will be lost if you don't save them.";

/// The question whether to save the unsaved changes to the Project called `name`.
fn save_question(name: &str) -> String {
    format!("Do you want to save the changes to {name}?")
}

fn save_buttons() -> rfd::MessageButtons {
    rfd::MessageButtons::YesNoCancelCustom(SAVE.to_owned(), DONT_SAVE.to_owned(), CANCEL.to_owned())
}

/// What the button that closed the question means.
fn save_changes(answer: &rfd::MessageDialogResult) -> SaveChanges {
    match answer {
        rfd::MessageDialogResult::Custom(label) if label == SAVE => SaveChanges::Save,
        rfd::MessageDialogResult::Custom(label) if label == DONT_SAVE => SaveChanges::DontSave,
        _ => SaveChanges::Cancel,
    }
}

fn main() -> eframe::Result {
    let log_path = default_log_path();
    if let Some(path) = &log_path {
        // Panics only if logging was already set up, and nothing runs before this.
        log_subscriber(path.clone()).init();
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(window_size())
            .with_min_inner_size(window_min_size()),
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
            // With a parent, macOS opens the dialog as a sheet on the window.
            let on_window = rfd::AsyncMessageDialog::new().set_parent(cc);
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
                    save_changes(
                        &rfd::MessageDialog::new()
                            .set_title(save_question(name))
                            .set_description(SAVE_DESCRIPTION)
                            .set_buttons(save_buttons())
                            .show(),
                    )
                }),
                open_save_changes_question: Box::new(move |name: &str| {
                    let answer = on_window
                        .clone()
                        .set_title(save_question(name))
                        .set_description(SAVE_DESCRIPTION)
                        .set_buttons(save_buttons())
                        .show();
                    Box::pin(async { save_changes(&answer.await) })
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
