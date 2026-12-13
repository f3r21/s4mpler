//! Project folders on disk (ADR-0006): the dialogs that pick them, reading a Project's
//! Sources back with their hash check, and copying them for Save As.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
use objc2_foundation::{
    NSCalendar, NSDate, NSDateFormatter, NSFileManager, NSLocale, NSString, NSURL,
};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_media::SourceAudio;
use s4mpler_project::{PROJECT_EXTENSION, ProjectFileError, SCHEMA_VERSION, Source, UNTITLED};

use crate::{APP_NAME, default_settings_path};

/// The folder of a Project that holds a copy of every imported file.
const SOURCES_FOLDER: &str = "sources";

/// The dialogs of File > New, Open…, Save and Save As….
pub struct ProjectDialogs {
    /// Picks the Project folder to open; `None` when the user cancels.
    pub pick_project: Box<dyn FnMut() -> Option<PathBuf>>,
    /// Picks where to save the Project; `None` when the user cancels.
    pub pick_save_location: Box<dyn FnMut() -> Option<PathBuf>>,
    /// Asks whether to restore the newer recovery copy of the Project with this name.
    pub offer_restore: Box<dyn FnMut(&str) -> bool>,
    /// Asks whether to save the unsaved changes to the Project with this name before
    /// New, Open… or Quit discards them.
    pub ask_to_save_changes: Box<dyn FnMut(&str) -> SaveChanges>,
    /// Opens the same question before macOS quits the app, without waiting for the answer:
    /// the app goes on while it is open, so that its window can show behind it.
    pub open_save_changes_question: Box<dyn FnMut(&str) -> SaveChangesAnswer>,
}

/// The answer to come to an open question whether to save unsaved changes.
pub type SaveChangesAnswer = Pin<Box<dyn Future<Output = SaveChanges>>>;

/// Moves a folder to the user's Trash.
pub type MoveToTrash = Box<dyn FnMut(&Path) -> anyhow::Result<()>>;

/// [`MoveToTrash`] as the shipped app does it.
///
/// # Errors
///
/// When macOS can't move `folder` there; it stays where it is.
pub fn move_to_trash(folder: &Path) -> anyhow::Result<()> {
    let url = NSURL::from_directory_path(folder).context("its path is not valid")?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| {
            // The app's message ends the sentence itself.
            anyhow::anyhow!("{}", error.to_string().trim_end_matches('.'))
        })
}

/// The answer to whether to save unsaved changes before they are discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveChanges {
    /// Save the Project, then go on.
    Save,
    /// Go on without saving.
    DontSave,
    /// Keep the Project as it is and don't go on.
    Cancel,
}

impl Default for ProjectDialogs {
    /// Dialogs with no answer prepared: each panics when it is asked, so an app driven
    /// without dialogs, as in tests, never has one cancelled silently. The shipped app
    /// replaces all of them before its first frame.
    fn default() -> Self {
        Self {
            pick_project: Box::new(|| unanswered("the Open dialog")),
            pick_save_location: Box::new(|| unanswered("the Save As dialog")),
            offer_restore: Box::new(|_| unanswered("the offer to restore a recovery copy")),
            ask_to_save_changes: Box::new(|_| unanswered("the question whether to save changes")),
            open_save_changes_question: Box::new(|_| {
                unanswered("the question whether to save changes before macOS quits the app")
            }),
        }
    }
}

/// Panics: `dialog` was asked and no answer was prepared for it.
fn unanswered(dialog: &str) -> ! {
    panic!("{dialog} was asked with no answer prepared")
}

/// Where the app keeps untitled Projects:
/// `~/Library/Application Support/s4mpler/Untitled/`, beside its settings; under the
/// temporary directory when the home folder is unknown.
pub fn default_untitled_directory() -> PathBuf {
    default_settings_path().map_or_else(
        || std::env::temp_dir().join(APP_NAME).join(UNTITLED),
        |settings| settings.with_file_name(UNTITLED),
    )
}

/// The name of the Project in `folder`: its folder name without `.s4mpler`.
pub fn project_name(folder: &Path) -> String {
    folder.file_stem().map_or_else(
        || folder.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

/// The name of `path` as the user knows it: its file name.
pub fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `time` in local time, as messages write it: "today 7:53 AM", or with the date,
/// "Mar 4, 2025 4:05 PM", on another day.
pub fn day_and_time(time: SystemTime) -> String {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    };
    let date = NSDate::dateWithTimeIntervalSince1970(seconds);
    let format = if NSCalendar::currentCalendar().isDateInToday(&date) {
        "'today' h:mm a"
    } else {
        "MMM d, yyyy h:mm a"
    };
    let formatter = NSDateFormatter::new();
    // The app is in English only; this locale also ignores the user's 24-hour setting.
    formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(
        &NSString::from_str("en_US_POSIX"),
    )));
    formatter.setDateFormat(Some(&NSString::from_str(format)));
    formatter.stringFromDate(&date).to_string()
}

/// Whether `a` and `b` are the same folder, reached through a symlink or not.
pub fn is_same_folder(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// `path` with the `.s4mpler` extension added when it has another one or none.
pub fn with_project_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|extension| extension == PROJECT_EXTENSION)
    {
        return path;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(PROJECT_EXTENSION);
    PathBuf::from(name)
}

/// Why a Project folder can't be opened, as the end of a message
/// (`design/README.md`, Content).
pub fn open_failure_reason(error: &ProjectFileError) -> String {
    match error {
        ProjectFileError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
            "it holds no project.json".to_owned()
        }
        ProjectFileError::Io { source, .. } => format!("it can't be read ({source})"),
        ProjectFileError::UnsupportedSchemaVersion(version) => {
            format!(
                "its project.json has schema version {version}; \
                 this s4mpler reads up to version {SCHEMA_VERSION}"
            )
        }
        ProjectFileError::Json(_)
        | ProjectFileError::NoPattern
        | ProjectFileError::DuplicatePatternId(_)
        | ProjectFileError::NoNextId(_)
        | ProjectFileError::Inconsistent(_) => "its project.json is damaged".to_owned(),
    }
}

/// Whether a newer version of s4mpler wrote the Project that failed to load with `error`.
pub fn is_from_newer_version(error: &ProjectFileError) -> bool {
    matches!(error, ProjectFileError::UnsupportedSchemaVersion(version) if *version > SCHEMA_VERSION)
}

/// Why a Source of a Project can't be played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingSource {
    /// Its file is not in `sources/`.
    Missing,
    /// Its file's content hash differs from the one recorded at import.
    Changed,
    /// Its file can't be decoded any more.
    Undecodable,
}

impl MissingSource {
    /// What the Sources list shows in place of the Source's details.
    pub fn details(self) -> &'static str {
        match self {
            Self::Missing => "Missing from sources/",
            Self::Changed => "Changed since it was imported",
            Self::Undecodable => "Can't be decoded",
        }
    }

    /// The message that names `source` and the reason.
    pub fn message(self, source: &Source) -> String {
        let name = &source.file_name;
        match self {
            Self::Missing => format!("{name} is missing from sources/; its Chops can't play."),
            Self::Changed => {
                format!("{name} has changed since it was imported; its Chops can't play.")
            }
            Self::Undecodable => format!("{name} can't be decoded; its Chops can't play."),
        }
    }
}

/// Reads and decodes the file of `source` in the Project `folder`, checking that it is
/// the file that was imported, with its copy at the engine `rate`.
///
/// # Errors
///
/// Why the Source can't be played.
pub fn load_source(
    folder: &Path,
    source: &Source,
    rate: SampleRate,
) -> Result<(SourceAudio, StereoBuffer), MissingSource> {
    let path = folder.join(SOURCES_FOLDER).join(&source.file_name);
    let bytes = std::fs::read(&path).map_err(|err| {
        tracing::warn!("{} can't be read: {err}", path.display());
        MissingSource::Missing
    })?;
    if s4mpler_media::content_hash(&bytes) != source.content_hash.0 {
        return Err(MissingSource::Changed);
    }
    let extension = Path::new(&source.file_name)
        .extension()
        .and_then(|extension| extension.to_str());
    SourceAudio::decode_playable(bytes, extension, rate).map_err(|err| {
        tracing::warn!("{} can't be decoded: {err:?}", path.display());
        MissingSource::Undecodable
    })
}

/// Copies the files of `sources` that exist in `from`'s `sources/` folder into `to`'s.
///
/// # Errors
///
/// When a file can't be copied.
pub fn copy_sources<'a>(
    from: &Path,
    to: &Path,
    sources: impl IntoIterator<Item = &'a Source>,
) -> std::io::Result<()> {
    let target = to.join(SOURCES_FOLDER);
    std::fs::create_dir_all(&target)?;
    for source in sources {
        let file = from.join(SOURCES_FOLDER).join(&source.file_name);
        if file.exists() {
            std::fs::copy(&file, target.join(&source.file_name))?;
        }
    }
    Ok(())
}
