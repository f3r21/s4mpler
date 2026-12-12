//! The open Project as a session: New, Open…, Save, Save As…, the recovery copy, and
//! importing Sources with the memory warning.

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui;
use s4mpler_project::{
    Edit, OpenProject, Project, ProjectFileError, SourceFrames, UNTITLED, UntitledProjects,
};

use crate::audio::AudioOutput;
use crate::engine_mapping::{chops_of, engine_pads_at, settings_of};
use crate::pad_area::PadArea;
use crate::project_files::{self, SaveChanges};
use crate::transport::first_source;
use crate::{
    App, LoadedSource, RECOVERY_INTERVAL, SOURCES_MEMORY_WARNING, Transport, View, import,
};

impl App {
    /// Replaces the open Project with `project`, kept in `folder`, with an empty history,
    /// reads its Sources and restarts audio with its Pads. A Source that can't be played
    /// is marked missing and named in a message, and its Chops stay silent.
    pub(crate) fn replace_project(&mut self, project: Project, folder: PathBuf, located: bool) {
        // Opening the folder of the untitled Project itself must not delete it.
        if self.project_located || !project_files::is_same_folder(&folder, &self.project_folder) {
            self.leave_project_folder();
        }
        self.loaded.clear();
        self.missing.clear();
        self.import_messages.clear();
        self.project_messages.clear();
        let rate = self.audio.sample_rate();
        for source in project.sources() {
            match project_files::load_source(&folder, source, rate) {
                Ok((audio, playback)) => {
                    self.loaded.insert(
                        source.id,
                        LoadedSource::new(audio, playback, &self.egui_ctx),
                    );
                }
                Err(missing) => {
                    let message = missing.message(source);
                    tracing::warn!("{message}");
                    self.project_messages.push(message);
                    self.missing.insert(source.id, missing);
                }
            }
        }
        self.memory_warned = false;
        if let Some(warning) = self.memory_warning() {
            self.project_messages.push(warning);
        }
        self.engine_chops = chops_of(&project);
        self.engine_settings = settings_of(&project);
        self.draft = None;
        let opened = AudioOutput::open(&self.host, &self.settings, |rate| {
            engine_pads_at(&project, &mut self.loaded, rate)
        });
        match opened {
            Ok(audio) => self.audio = audio,
            Err(err) => {
                tracing::error!("audio restart failed: {err:#}");
                self.project_messages.push(format!(
                    "{} can't play the Project: {err:#}.",
                    self.audio.config().device
                ));
            }
        }
        self.shown_source = first_source(&project);
        // The new audio output plays no Source.
        self.transport = Transport::Stopped;
        self.playhead = SourceFrames(0);
        self.range = None;
        self.tap = None;
        self.chop_message = None;
        self.last_written = project.clone();
        self.saved = Some(project.clone());
        self.project = OpenProject::new(project);
        self.pad_area = PadArea::new();
        self.show_pad_chops(|_| true);
        self.project_folder = folder;
        self.project_located = located;
        self.recovery_due = None;
    }

    /// File > New: an empty, untitled Project, once the user agrees to discard unsaved
    /// changes.
    pub(crate) fn new_project(&mut self) {
        if self.resolve_unsaved_changes() {
            self.replace_project(Project::new(), self.untitled.new_folder(), false);
        }
    }

    /// s4mpler > Quit: closes the window, which ends the app, once the user agrees to
    /// discard unsaved changes.
    pub(crate) fn quit(&mut self, ctx: &egui::Context) {
        if !self.quitting && self.resolve_unsaved_changes() {
            self.start_quitting();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The user agreed to quit: the app closes, its Project's changes saved or discarded.
    pub(crate) fn start_quitting(&mut self) {
        self.quitting = true;
        self.leave_project_folder();
    }

    /// Cleans up the Project's folder as the app leaves it: its changes were saved,
    /// discarded or undone, so it holds nothing to restore. Removes the recovery copy of
    /// a Project the user saved or opened, and the whole folder of an untitled one, whose
    /// imported Sources are large.
    fn leave_project_folder(&self) {
        if !self.project_located {
            Self::delete_untitled(&self.project_folder);
        } else if let Err(err) = Project::discard_recovery(&self.project_folder) {
            tracing::warn!("the recovery copy can't be removed: {err}");
        }
    }

    /// Deletes the untitled Project in `folder`.
    fn delete_untitled(folder: &Path) {
        if let Err(err) = UntitledProjects::delete(folder) {
            tracing::warn!("the untitled Project can't be deleted: {err}");
        }
    }

    /// On launch, before the first frame: offers to restore the newest untitled Project
    /// that a crash left with a recovery copy, and deletes those left without one.
    /// Discarding the offered one deletes it, so the next launch offers an older one.
    #[must_use]
    pub fn offer_untitled_restore(mut self) -> Self {
        match self.untitled.clean_up() {
            Ok(Some(folder)) if (self.dialogs.offer_restore)(UNTITLED) => {
                self.view = View::Chop;
                match Project::load_recovery(&folder) {
                    Ok(project) => {
                        self.replace_project(project, folder, false);
                        self.saved = None;
                    }
                    Err(err) => self.open_failed(&folder, &err),
                }
            }
            Ok(Some(folder)) => Self::delete_untitled(&folder),
            Ok(None) => {}
            Err(err) => tracing::warn!("untitled Projects can't be looked up: {err}"),
        }
        self
    }

    /// Whether the Project has edits since it was last saved or opened, a Fader dragged
    /// right now included.
    fn has_unsaved_changes(&self) -> bool {
        self.draft.is_some() || self.saved.as_ref() != Some(self.project.project())
    }

    /// Asks whether to save unsaved changes before they are discarded, and saves them if
    /// the user says so. Returns whether to go on: with no unsaved changes, after Don't
    /// Save, or after a save that succeeded. Save makes a Fader dragged right now an
    /// edit first, so its value is saved; the other answers leave the drag as it is.
    pub(crate) fn resolve_unsaved_changes(&mut self) -> bool {
        if !self.has_unsaved_changes() {
            return true;
        }
        let name = if self.project_located {
            project_files::project_name(&self.project_folder)
        } else {
            UNTITLED.to_owned()
        };
        match (self.dialogs.ask_to_save_changes)(&name) {
            SaveChanges::Save => {
                if let Some((pad, settings)) = self.draft.take() {
                    self.edit_pad_settings(pad, settings);
                }
                self.save_project()
            }
            SaveChanges::DontSave => true,
            SaveChanges::Cancel => false,
        }
    }

    /// File > Open…: opens the Project folder the user picks, offering to restore its
    /// recovery copy when that is newer than its `project.json`, and shows the Chop View.
    /// First asks whether to save unsaved changes.
    pub(crate) fn open_project(&mut self) {
        if !self.resolve_unsaved_changes() {
            return;
        }
        let Some(folder) = (self.dialogs.pick_project)() else {
            return;
        };
        // The Chop View lists the Sources and what went wrong opening them.
        self.view = View::Chop;
        let restore = Project::has_newer_recovery(&folder)
            && (self.dialogs.offer_restore)(&project_files::project_name(&folder));
        let loaded = if restore {
            Project::load_recovery(&folder)
        } else {
            Project::load(&folder)
        };
        match loaded {
            Ok(project) => {
                self.replace_project(project, folder, true);
                if restore {
                    self.saved = None;
                }
            }
            Err(err) => self.open_failed(&folder, &err),
        }
    }

    /// Says in a message why the Project in `folder` can't be opened.
    fn open_failed(&mut self, folder: &Path, err: &ProjectFileError) {
        tracing::warn!("{} can't be opened: {err}", folder.display());
        self.project_messages = vec![format!(
            "{} can't be opened: {}.",
            project_files::display_name(folder),
            project_files::open_failure_reason(err)
        )];
    }

    /// File > Save: saves where the Project was opened or last saved, or asks where.
    /// Returns whether it saved.
    pub(crate) fn save_project(&mut self) -> bool {
        if self.project_located {
            self.save_into(self.project_folder.clone())
        } else {
            self.save_project_as()
        }
    }

    /// File > Save As…: saves the Project, with copies of its Sources and of those a redo
    /// can bring back, into a folder the user picks, and keeps working there. Returns
    /// whether it saved. Saving an untitled Project deletes the untitled folder it was
    /// kept in.
    pub(crate) fn save_project_as(&mut self) -> bool {
        let Some(folder) = (self.dialogs.pick_save_location)() else {
            return false;
        };
        let folder = project_files::with_project_extension(folder);
        if folder != self.project_folder
            && let Err(err) = project_files::copy_sources(
                &self.project_folder,
                &folder,
                self.project
                    .project()
                    .sources()
                    .iter()
                    .chain(self.project.undone_sources()),
            )
        {
            self.save_failed(&folder, &err);
            return false;
        }
        let untitled = (!self.project_located).then(|| self.project_folder.clone());
        let saved = self.save_into(folder);
        if saved && let Some(untitled) = untitled {
            Self::delete_untitled(&untitled);
        }
        saved
    }

    /// Writes the Project into `folder` and makes it the Project's folder. Returns
    /// whether it saved.
    pub(crate) fn save_into(&mut self, folder: PathBuf) -> bool {
        match self.project.save(&folder) {
            Ok(()) => {
                self.last_written = self.project.project().clone();
                self.saved = Some(self.project.project().clone());
                self.project_folder = folder;
                self.project_located = true;
                true
            }
            Err(err) => {
                self.save_failed(&folder, &err);
                false
            }
        }
    }

    /// Names `folder` and `err` in a message.
    pub(crate) fn save_failed(&mut self, folder: &std::path::Path, err: &dyn std::fmt::Display) {
        let message = format!(
            "{} can't be saved: {err}.",
            project_files::display_name(folder)
        );
        tracing::warn!("{message}");
        self.project_messages.push(message);
    }

    /// Writes the recovery copy when `RECOVERY_INTERVAL` has passed and the Project
    /// changed since it was last written, and asks egui to wake up when the next one is
    /// due. Writes none once the app is quitting.
    pub(crate) fn keep_recovery_copy(&mut self, ctx: &egui::Context) {
        if self.quitting {
            // The user answered whether to keep the changes: nothing to recover.
            return;
        }
        let now = ctx.input(|input| input.time);
        let due = *self.recovery_due.get_or_insert(now + RECOVERY_INTERVAL);
        if now >= due {
            let project = self.project.project();
            if *project != self.last_written {
                match project.save_recovery(&self.project_folder) {
                    Ok(()) => self.last_written = project.clone(),
                    Err(err) => tracing::warn!("the recovery copy can't be written: {err}"),
                }
            }
            self.recovery_due = Some(now + RECOVERY_INTERVAL);
        }
        let wait = self.recovery_due.map_or(RECOVERY_INTERVAL, |due| due - now);
        ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.0)));
    }

    /// Imports each file of `paths` as a Source, in order, and shows the last one
    /// imported in the Chop View. Each refused file leaves a message under the Sources
    /// list; the Project keeps the others.
    pub(crate) fn import(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        self.view = View::Chop;
        self.import_messages.clear();
        let rate = self.audio.sample_rate();
        for path in paths {
            match import::import(path, self.project.project(), &self.project_folder, rate) {
                Ok(imported) => {
                    let id = imported.source.id;
                    self.project
                        .apply(Edit::AddSource(imported.source))
                        .expect("an imported Source has a free id");
                    let loaded =
                        LoadedSource::new(imported.audio, imported.playback, &self.egui_ctx);
                    self.loaded.insert(id, loaded);
                    self.show_source(Some(id));
                }
                Err(message) => {
                    tracing::warn!("{message}");
                    self.import_messages.push(message);
                }
            }
        }
        if let Some(warning) = self.memory_warning() {
            self.import_messages.push(warning);
        }
    }

    /// The warning that the Sources take over 2 GB of memory (M1-AC-26), the first time
    /// they do in this Project session.
    pub(crate) fn memory_warning(&mut self) -> Option<String> {
        let bytes = self.sources_memory();
        if bytes <= SOURCES_MEMORY_WARNING || self.memory_warned {
            return None;
        }
        self.memory_warned = true;
        let message = format!(
            "The Sources of this Project take {:.2} GB of memory, over 2 GB; \
             the Mac may run short of memory.",
            bytes as f64 / 1e9
        );
        tracing::warn!("{message}");
        Some(message)
    }

    /// Bytes of memory the Sources take: their decoded audio and their engine-rate copies.
    pub(crate) fn sources_memory(&self) -> u64 {
        self.loaded
            .values()
            .map(|loaded| {
                let decoded = loaded.audio.frames() * loaded.audio.channels() as u64;
                let playback = loaded.playback.frames().len() as u64 * 2;
                (decoded + playback) * size_of::<f32>() as u64
            })
            .sum()
    }
}
