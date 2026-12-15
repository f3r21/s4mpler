//! The open Project as a session: New, Open…, Save, Save As…, the recovery copy, and
//! importing Sources with the memory warning.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::task::{self, Poll, Wake, Waker};
use std::time::Duration;

use eframe::egui;
use s4mpler_project::{
    Edit, OpenProject, Project, ProjectFileError, RecoverableProject, SourceFrames, UNTITLED,
    UntitledProjects,
};

use crate::audio::AudioOutput;
use crate::engine_mapping::{chops_of, engine_pads_at, settings_of};
use crate::overdub::Overdub;
use crate::pad_area::PadArea;
use crate::pattern_list::PatternChoice;
use crate::project_files::{self, MoveToTrash, SaveChanges};
use crate::song_strip::SongStrip;
use crate::transport::first_source;
use crate::{
    App, LoadedSource, RECOVERY_INTERVAL, SOURCES_MEMORY_WARNING, Transport, UntitledRestore, View,
    import, termination,
};

/// Runs a frame once an open question is answered.
struct RepaintOnWake(egui::Context);

impl Wake for RepaintOnWake {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

impl App {
    /// Replaces the open Project with `project`, kept in `folder`, with an empty history,
    /// reads its Sources and restarts audio with its Pads. A Source that can't be played
    /// is marked missing and named in a message, and its Chops stay silent. A `restored`
    /// Project, read from the recovery copy in `folder`, has unsaved changes, and that
    /// copy is kept until they are saved or discarded.
    pub(crate) fn replace_project(
        &mut self,
        project: Project,
        folder: PathBuf,
        located: bool,
        restored: bool,
    ) {
        // Opening the folder of the untitled Project itself must not delete it, nor
        // reopening the open Project from its recovery copy delete that copy.
        if !project_files::is_same_folder(&folder, &self.project_folder)
            || (self.project_located && !restored)
        {
            Self::leave_project_folder(&self.project_folder, self.project_located);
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
        self.transport_draft = None;
        self.swing_draft = None;
        self.hit_draft = None;
        let opened = AudioOutput::open(&self.host, &self.settings, |rate| {
            engine_pads_at(&project, &mut self.loaded, rate)
        });
        match opened {
            Ok(audio) => self.audio = audio,
            Err(err) => {
                tracing::error!("audio restart failed: {err:#}");
                // The old output goes on: it may still play a Pattern or the Song of the old Project.
                self.audio.stop_playback();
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
        self.saved = (!restored).then(|| project.clone());
        self.patterns = PatternChoice::new(&project);
        self.song = SongStrip::new(&project);
        self.status_message = None;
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
            self.replace_project(Project::new(), self.untitled.new_folder(), false, false);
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

    /// Quit in the Dock menu, logout, restart and shutdown: lets macOS quit the app once
    /// the user agrees to discard unsaved changes, and stops it otherwise. They can come
    /// while the app is hidden or behind another one, so it comes to the front to ask. The
    /// question stays open across frames: the window can't show while a frame waits.
    pub(crate) fn answer_termination_requests(&mut self, ctx: &egui::Context) {
        loop {
            if let Some((reply, mut answer)) = self.termination_question.take() {
                // The menu bar still works while the question is open on the window. Dropped
                // here, or those of a covered window would run after the answer.
                self.menu_commands.pending().for_each(drop);
                let waker = Waker::from(Arc::new(RepaintOnWake(ctx.clone())));
                match answer.as_mut().poll(&mut task::Context::from_waker(&waker)) {
                    Poll::Ready(answer) => {
                        if self.follow_save_changes(answer) {
                            self.start_quitting();
                        }
                        reply(self.quitting);
                    }
                    Poll::Pending => {
                        self.termination_question = Some((reply, answer));
                        return;
                    }
                }
            } else if let Ok(reply) = self.termination_requests.try_recv() {
                if !self.quitting && self.has_unsaved_changes() {
                    termination::come_to_front();
                    let name = self.project_name();
                    let answer = (self.dialogs.open_save_changes_question)(&name);
                    self.termination_question = Some((reply, answer));
                } else {
                    if !self.quitting {
                        self.start_quitting();
                    }
                    reply(true);
                }
            } else {
                return;
            }
        }
    }

    /// The user agreed to quit: the app closes, its Project's changes saved or discarded.
    pub(crate) fn start_quitting(&mut self) {
        self.quitting = true;
        Self::leave_project_folder(&self.project_folder, self.project_located);
    }

    /// Cleans up the Project's `folder` as the app leaves it: its changes were saved,
    /// discarded or undone, so it holds nothing to restore. Removes the recovery copy of
    /// a Project the user saved or opened (`located`), and the whole folder of an untitled
    /// one, whose imported Sources are large.
    fn leave_project_folder(folder: &Path, located: bool) {
        if !located {
            Self::delete_untitled(folder);
        } else if let Err(err) = Project::discard_recovery(folder) {
            tracing::warn!("the recovery copy can't be removed: {err}");
        }
    }

    /// Deletes the untitled Project in `folder`.
    fn delete_untitled(folder: &Path) {
        if let Err(err) = UntitledProjects::delete(folder) {
            tracing::warn!("the untitled Project can't be deleted: {err}");
        }
    }

    /// On launch: deletes the untitled Projects that a crash left without a recovery
    /// copy, and offers to restore the newest of the others once the window shows.
    /// `move_to_trash` takes the folders of those whose recovery copy can't be read.
    #[must_use]
    pub fn offer_untitled_restore(mut self, move_to_trash: MoveToTrash) -> Self {
        match self.untitled.clean_up() {
            Ok(projects) if projects.is_empty() => {}
            Ok(projects) => {
                self.untitled_restore = Some(UntitledRestore {
                    projects,
                    move_to_trash,
                    waiting: false,
                });
            }
            Err(err) => tracing::warn!("untitled Projects can't be looked up: {err}"),
        }
        self
    }

    /// Offers, once, to restore the newest untitled Project whose recovery copy can be
    /// read, and says in a message why each newer one can't be restored; several are told
    /// apart by when they were last edited. Discarding the offered one deletes it, so the
    /// next launch offers an older one. When the user cancels the question about unsaved
    /// changes that comes first, the offer waits until the Project has none.
    pub(crate) fn restore_untitled(&mut self, ctx: &egui::Context) {
        if ctx.cumulative_frame_nr() == 0 {
            // eframe shows the window only once the first frame is painted.
            ctx.request_repaint();
            return;
        }
        let Some(mut restore) = self.untitled_restore.take() else {
            return;
        };
        if self.quitting {
            // The untitled Projects stay for the next launch.
            return;
        }
        // A command may have come in with the first frame.
        let go_on = if restore.waiting {
            !self.has_unsaved_changes()
        } else {
            self.resolve_unsaved_changes()
        };
        if !go_on {
            restore.waiting = true;
            self.untitled_restore = Some(restore);
            return;
        }
        let mut unreadable = Vec::new();
        let mut readable = None;
        for RecoverableProject {
            folder,
            last_written,
        } in restore.projects
        {
            match Project::load_recovery(&folder) {
                Ok(project) => {
                    readable = Some((project, folder));
                    break;
                }
                Err(err) => unreadable.push((folder, last_written, err)),
            }
        }
        let several = unreadable.len() > 1;
        let messages: Vec<String> = unreadable
            .iter()
            .map(|(folder, last_written, err)| {
                let name = match last_written {
                    Some(time) if several => {
                        format!(
                            "{UNTITLED} (last edited {})",
                            project_files::day_and_time(*time)
                        )
                    }
                    _ => UNTITLED.to_owned(),
                };
                set_aside_unreadable(folder, &name, err, &mut restore.move_to_trash)
            })
            .collect();
        if let Some((project, folder)) = readable {
            if (self.dialogs.offer_restore)(UNTITLED) {
                self.view = View::Chop;
                self.replace_project(project, folder, false, true);
            } else {
                Self::delete_untitled(&folder);
            }
        }
        if !messages.is_empty() {
            // The Chop View shows the messages.
            self.view = View::Chop;
            self.project_messages.splice(0..0, messages);
        }
    }

    /// Whether the Project has edits since it was last saved or opened, the one that a
    /// Fader, a Readout or a Hit dragged or a Gate Pad held in Overdub right now would make
    /// included.
    fn has_unsaved_changes(&self) -> bool {
        self.drags_change_project()
            || self.patterns.overdub().is_some_and(Overdub::has_unrecorded)
            || self.saved.as_ref() != Some(self.project.project())
    }

    /// Asks whether to save unsaved changes before they are discarded, and saves them if
    /// the user says so. Returns whether to go on: with no unsaved changes, after Don't
    /// Save, or after a save that succeeded.
    pub(crate) fn resolve_unsaved_changes(&mut self) -> bool {
        if !self.has_unsaved_changes() {
            return true;
        }
        let name = self.project_name();
        let answer = (self.dialogs.ask_to_save_changes)(&name);
        self.follow_save_changes(answer)
    }

    /// The name of the Project, as the questions about it say it.
    fn project_name(&self) -> String {
        if self.project_located {
            project_files::project_name(&self.project_folder)
        } else {
            UNTITLED.to_owned()
        }
    }

    /// Does what the user answered about unsaved changes, and returns whether to go on
    /// and discard those left. Save makes a Fader or a Readout dragged right now an edit
    /// first, so its value is saved, and records the Pads held; the other answers leave the
    /// drag and the Pads as they are.
    fn follow_save_changes(&mut self, answer: SaveChanges) -> bool {
        match answer {
            SaveChanges::Save => {
                self.end_drags();
                self.record_held_presses();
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
            Ok(project) => self.replace_project(project, folder, true, restore),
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
    /// can bring back, into a folder the user picks, and keeps working there. Picking the
    /// Project's own folder saves in place; another untitled Project's folder, one inside
    /// any, or one in the Project's recovery folder is refused. Returns whether it saved.
    /// Saving elsewhere removes the recovery copy from the old folder, or deletes that
    /// folder if it was an untitled Project's.
    pub(crate) fn save_project_as(&mut self) -> bool {
        let Some(folder) = (self.dialogs.pick_save_location)() else {
            return false;
        };
        let folder = project_files::with_project_extension(folder);
        if project_files::is_same_folder(&folder, &self.project_folder) {
            // Copying the Sources onto themselves would empty them.
            return self.save_into(self.project_folder.clone());
        }
        if let Some(untitled) = self.untitled.project_at(&folder) {
            // The Chop View shows the message.
            self.view = View::Chop;
            let name = project_files::display_name(&untitled);
            let reason = if project_files::is_same_folder(&folder, &untitled) {
                format!("{name} is the folder of another untitled Project")
            } else {
                format!("it would be inside {name}, the folder of an untitled Project")
            };
            self.save_failed(&folder, &reason);
            return false;
        }
        if Project::is_in_recovery_folder(&self.project_folder, &folder) {
            // The clean-up of the old folder would delete the Project just saved.
            self.view = View::Chop;
            let name = project_files::display_name(&self.project_folder);
            let reason =
                format!("it would be inside .recovery, the folder of {name}'s recovery copy");
            self.save_failed(&folder, &reason);
            return false;
        }
        if let Err(err) = project_files::copy_sources(
            &self.project_folder,
            &folder,
            self.project
                .project()
                .sources()
                .iter()
                .chain(self.project.undone_sources()),
        ) {
            self.save_failed(&folder, &err);
            return false;
        }
        let (old_folder, old_located) = (self.project_folder.clone(), self.project_located);
        let saved = self.save_into(folder);
        if saved {
            Self::leave_project_folder(&old_folder, old_located);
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
                    self.edit(Edit::AddSource(imported.source))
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
                let decoded = loaded.audio.frames().0 * loaded.audio.channels() as u64;
                let playback = loaded.playback.frames().len() as u64 * 2;
                (decoded + playback) * size_of::<f32>() as u64
            })
            .sum()
    }
}

/// Moves the folder of an untitled Project whose recovery copy failed to load with `err`
/// to the Trash, unless a newer version of s4mpler wrote it. Returns the message that
/// says why the Project, called `name`, can't be restored and where its folder is. The
/// user never chose the folder's own name, so only the log has it.
fn set_aside_unreadable(
    folder: &Path,
    name: &str,
    err: &ProjectFileError,
    move_to_trash: &mut MoveToTrash,
) -> String {
    let message = if project_files::is_from_newer_version(err) {
        format!(
            "{name} can't be restored: a newer version of s4mpler wrote it. \
             Its folder was kept."
        )
    } else {
        let outcome = match move_to_trash(folder) {
            Ok(()) => "Its folder was moved to the Trash.".to_owned(),
            Err(err) => {
                // macOS names the folder, with or without its extension.
                let err = err
                    .to_string()
                    .replace(&project_files::display_name(folder), UNTITLED)
                    .replace(&project_files::project_name(folder), UNTITLED);
                format!("Its folder was kept: it can't be moved to the Trash ({err}).")
            }
        };
        let reason = project_files::open_failure_reason(err);
        format!("{name} can't be restored: {reason}. {outcome}")
    };
    tracing::warn!("{}: {message}", folder.display());
    message
}
