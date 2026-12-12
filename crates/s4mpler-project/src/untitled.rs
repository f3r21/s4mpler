//! The folders of untitled Projects: Projects never saved to a place the user chose.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::project::{PROJECT_FILE, RECORDINGS_FOLDER, RECOVERY_FOLDER, SOURCES_FOLDER};
use crate::{Project, ProjectFileError};

/// The name of a Project that was never saved.
pub const UNTITLED: &str = "Untitled";
/// The extension of a Project folder (ADR-0006).
pub const PROJECT_EXTENSION: &str = "s4mpler";
/// The file every running app holds a shared lock on, so that another one starting
/// doesn't take the Projects open in it for ones left by a crash.
const LOCK_FILE: &str = ".lock";

/// The directory that keeps the folders of untitled Projects.
#[derive(Debug)]
pub struct UntitledProjects {
    directory: PathBuf,
    /// The locked [`LOCK_FILE`], from [`Self::clean_up`] on.
    lock: Option<File>,
}

impl UntitledProjects {
    /// The untitled Projects in `directory`, which need not exist yet.
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            lock: None,
        }
    }

    /// A folder for a new untitled Project; it is created only when something is
    /// written into it.
    #[must_use]
    pub fn new_folder(&self) -> PathBuf {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        self.directory
            .join(format!("{UNTITLED} {now}.{PROJECT_EXTENSION}"))
    }

    /// On launch: deletes the untitled Projects that have no recovery copy, and returns
    /// the folder of the one whose recovery copy was written last. While another running
    /// app uses the directory, deletes and returns nothing: the Projects may be open
    /// there.
    ///
    /// # Errors
    ///
    /// When the directory can't be created, locked or listed.
    pub fn clean_up(&mut self) -> Result<Option<PathBuf>, ProjectFileError> {
        let path = self.directory.join(LOCK_FILE);
        let failed = |error| ProjectFileError::io(&path, error);
        fs::create_dir_all(&self.directory).map_err(failed)?;
        let lock = File::create(&path).map_err(failed)?;
        let newest = match lock.try_lock() {
            Ok(()) => {
                let newest = self.delete_without_recovery();
                lock.unlock().map_err(failed)?;
                newest
            }
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        };
        // Waits at most for another app's own clean-up.
        lock.lock_shared().map_err(failed)?;
        self.lock = Some(lock);
        newest
    }

    /// Deletes the untitled Projects that have no recovery copy and returns the folder
    /// of the one whose recovery copy was written last. A folder that can't be checked or
    /// deleted is logged and left for the next launch.
    fn delete_without_recovery(&self) -> Result<Option<PathBuf>, ProjectFileError> {
        let failed = |error| ProjectFileError::io(&self.directory, error);
        let mut newest: Option<(SystemTime, PathBuf)> = None;
        for entry in fs::read_dir(&self.directory).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let folder = entry.path();
            let is_project = entry.file_type().map_err(failed)?.is_dir()
                && folder
                    .extension()
                    .is_some_and(|ext| ext == PROJECT_EXTENSION);
            if !is_project {
                continue;
            }
            match untitled_recovery_time(&folder) {
                Ok(Some(time)) => {
                    if newest.as_ref().is_none_or(|(latest, _)| time > *latest) {
                        newest = Some((time, folder));
                    }
                }
                Ok(None) => {
                    if let Err(err) = Self::delete(&folder) {
                        tracing::warn!("an untitled Project can't be deleted: {err}");
                    }
                }
                Err(err) => tracing::warn!("{} can't be checked: {err}", folder.display()),
            }
        }
        Ok(newest.map(|(_, folder)| folder))
    }

    /// Deletes the untitled Project in `folder`, if the folder exists: its recovery copy
    /// first, so an interrupted deletion leaves nothing to restore. A folder that holds
    /// a `project.json` is kept: the user saved a Project there. So is every other folder
    /// inside it, which may be a Project the user saved there.
    ///
    /// # Errors
    ///
    /// When the folder can't be checked or deleted.
    pub fn delete(folder: &Path) -> Result<(), ProjectFileError> {
        let failed = |error| ProjectFileError::io(folder, error);
        if folder.join(PROJECT_FILE).try_exists().map_err(failed)? {
            return Ok(());
        }
        Project::discard_recovery(folder)?;
        for sub in [SOURCES_FOLDER, RECORDINGS_FOLDER] {
            delete_files(&folder.join(sub)).map_err(failed)?;
        }
        delete_files(folder).map_err(failed)
    }
}

/// Deletes the files in `folder`, then `folder` itself unless it still holds folders.
fn delete_files(folder: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            fs::remove_file(entry.path())?;
        }
    }
    match fs::remove_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
        _ => Ok(()),
    }
}

/// When the recovery copy of the untitled Project in `folder` was written; `None` when
/// it has none, or when `folder` holds a saved Project.
fn untitled_recovery_time(folder: &Path) -> io::Result<Option<SystemTime>> {
    if folder.join(PROJECT_FILE).try_exists()? {
        return Ok(None);
    }
    match fs::metadata(folder.join(RECOVERY_FOLDER).join(PROJECT_FILE)) {
        Ok(metadata) => metadata.modified().map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
