//! The app's log file: where it is, what goes into it and how it stays small.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSURL};
use tracing::{Level, Subscriber};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt as _;

/// Bytes the log file may hold: 1 MB. A message that would take it further starts a new one.
const MAX_BYTES: u64 = 1_000_000;

/// How many old log files are kept: `s4mpler.1.log`, the newest, to `s4mpler.3.log`.
const OLD_FILES: usize = 3;

/// Shows a file selected in Finder.
pub type ShowInFinder = Box<dyn FnMut(&Path)>;

/// [`ShowInFinder`] as the shipped app does it.
pub fn show_in_finder(file: &Path) {
    if let Some(url) = NSURL::from_file_path(file) {
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }
}

/// Where the app keeps its log: `~/Library/Logs/s4mpler/s4mpler.log`; `None` when the
/// home folder is unknown.
pub fn default_path() -> Option<PathBuf> {
    std::env::home_dir().map(|home| {
        home.join("Library/Logs")
            .join(crate::APP_NAME)
            .join(format!("{}.log", crate::APP_NAME))
    })
}

/// What writes log messages to the file at `path`, each with its UTC time and level:
/// `info` and above from s4mpler's own crates, `warn` and above from dependencies. A
/// message that can't be written is dropped.
pub fn subscriber(path: PathBuf) -> impl Subscriber + Send + Sync {
    // A target is a module path, and the name of every crate of the app starts this way.
    let levels = Targets::new()
        .with_default(Level::WARN)
        .with_target(crate::APP_NAME, Level::INFO);
    let file = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        // It would report a message that can't be written on stderr, and panic without one.
        .log_internal_errors(false)
        .with_writer(Mutex::new(LogFile { path }));
    tracing_subscriber::registry().with(levels).with(file)
}

/// The log file. It is opened for each message, so it comes back if the user deletes it.
struct LogFile {
    path: PathBuf,
}

impl Write for LogFile {
    /// Adds `message`, one whole message, to the file, or to a new one when it is full.
    fn write(&mut self, message: &[u8]) -> io::Result<usize> {
        let held = std::fs::metadata(&self.path).map_or(0, |file| file.len());
        if held > 0 && held + message.len() as u64 > MAX_BYTES {
            set_aside(&self.path)?;
        }
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(message)?;
        Ok(message.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Makes the log file at `path` the newest old one, and the oldest one go.
fn set_aside(path: &Path) -> io::Result<()> {
    let old = |age: usize| path.with_extension(format!("{age}.log"));
    for age in (1..OLD_FILES).rev() {
        match std::fs::rename(old(age), old(age + 1)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    std::fs::rename(path, old(1))
}
