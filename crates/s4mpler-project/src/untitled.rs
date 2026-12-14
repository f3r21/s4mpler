//! The folders of untitled Projects: Projects never saved to a place the user chose.

use std::cmp::Reverse;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::project::{PROJECT_FILE, RECORDINGS_FOLDER, RECOVERY_FOLDER, SOURCES_FOLDER, resolve};
use crate::{Project, ProjectFileError};

/// The name of a Project that was never saved.
pub const UNTITLED: &str = "Untitled";
/// The extension of a Project folder (ADR-0006).
pub const PROJECT_EXTENSION: &str = "s4mpler";
/// The file every running app holds a shared lock on, so that another one starting
/// doesn't take the Projects open in it for ones left by a crash.
const LOCK_FILE: &str = ".lock";

/// An untitled Project that a crash left with a recovery copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoverableProject {
    pub folder: PathBuf,
    /// When the recovery copy was last written; `None` when that can't be read.
    pub last_written: Option<SystemTime>,
}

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

    /// The folder of the untitled Project that `path` is, or is inside of, symlinks
    /// resolved; `None` when there is none. `path` need not exist. A folder that holds a
    /// `project.json` is a saved Project's.
    #[must_use]
    pub fn project_at(&self, path: &Path) -> Option<PathBuf> {
        let directory = self.directory.canonicalize().ok()?;
        let resolved = resolve(path)?;
        let mut inside = resolved.strip_prefix(&directory).ok()?.components();
        let folder = directory.join(inside.next()?);
        let is_project = folder
            .extension()
            .is_some_and(|extension| extension == PROJECT_EXTENSION);
        let is_untitled =
            inside.next().is_some() || (folder.is_dir() && !folder.join(PROJECT_FILE).exists());
        (is_project && is_untitled).then_some(folder)
    }

    /// On launch: deletes the untitled Projects that have no recovery copy, and returns
    /// the others, the one whose recovery copy was written last first, after those whose
    /// time can't be read. While another running app uses the directory, deletes and
    /// returns nothing: the Projects may be open there.
    ///
    /// # Errors
    ///
    /// When the directory can't be created, locked or listed.
    pub fn clean_up(&mut self) -> Result<Vec<RecoverableProject>, ProjectFileError> {
        let path = self.directory.join(LOCK_FILE);
        let failed = |error| ProjectFileError::io(&path, error);
        fs::create_dir_all(&self.directory).map_err(failed)?;
        let lock = File::create(&path).map_err(failed)?;
        let recoverable = match lock.try_lock() {
            Ok(()) => {
                let recoverable = self.delete_without_recovery();
                lock.unlock().map_err(failed)?;
                recoverable
            }
            Err(TryLockError::WouldBlock) => Ok(Vec::new()),
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        };
        // Waits at most for another app's own clean-up.
        lock.lock_shared().map_err(failed)?;
        self.lock = Some(lock);
        recoverable
    }

    /// Deletes the untitled Projects that have no recovery copy and returns the others,
    /// in the order of [`Self::clean_up`]. A folder that can't be checked or deleted is
    /// logged and left for the next launch.
    fn delete_without_recovery(&self) -> Result<Vec<RecoverableProject>, ProjectFileError> {
        let failed = |error| ProjectFileError::io(&self.directory, error);
        let mut recoverable = Vec::new();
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
            match recoverable_project(&folder) {
                Ok(Some(project)) => recoverable.push(project),
                Ok(None) => {
                    if let Err(err) = Self::delete(&folder) {
                        tracing::warn!("an untitled Project can't be deleted: {err}");
                    }
                }
                Err(err) => tracing::warn!("{} can't be checked: {err}", folder.display()),
            }
        }
        // One with no known time comes first, so the launch tells the user that it can't
        // be read.
        recoverable.sort_by_key(|project| {
            (
                project.last_written.is_some(),
                Reverse(project.last_written),
            )
        });
        Ok(recoverable)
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

/// Closing the file alone would not always free the lock: a process that is being started
/// right then has a copy of it for a moment, and the next launch would find no Projects.
impl Drop for UntitledProjects {
    fn drop(&mut self) {
        if let Some(lock) = &self.lock
            && let Err(err) = lock.unlock()
        {
            tracing::warn!("the untitled Projects can't be unlocked: {err}");
        }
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

/// The untitled Project in `folder`; `None` when it has no recovery copy, or when
/// `folder` holds a saved Project.
fn recoverable_project(folder: &Path) -> io::Result<Option<RecoverableProject>> {
    if folder.join(PROJECT_FILE).try_exists()? {
        return Ok(None);
    }
    let copy = folder.join(RECOVERY_FOLDER).join(PROJECT_FILE);
    let last_written = match fs::metadata(copy).and_then(|metadata| metadata.modified()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        time => time.ok(),
    };
    Ok(Some(RecoverableProject {
        folder: folder.to_owned(),
        last_written,
    }))
}
