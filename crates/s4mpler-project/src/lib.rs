//! The s4mpler domain model: a Project with its Sources, Chops and the Pad Settings of
//! its 64 Pads, every edit as an undoable command, and `project.json` (ADR-0006).
//!
//! No audio, no UI and no file copying live here: the importer copies Source files into
//! the Project's `sources/` folder and adds them with [`Edit::AddSource`].

mod history;
mod pad;
mod project;
mod source;
mod untitled;

pub use history::{HISTORY_DEPTH, OpenProject};
pub use pad::{
    Attack, Bank, Cents, ChokeGroup, Cutoff, Filter, FilterType, OutOfRange, PADS_PER_BANK, Pad,
    PadId, PadSettings, Pan, Release, Resonance, Semitones, TriggerMode, VoiceMode, Volume,
};
pub use project::{Edit, EditError, Project, ProjectFileError, SCHEMA_VERSION};
pub use source::{
    Channels, Chop, ContentHash, Source, SourceFrames, SourceId, UnsupportedChannels,
};
pub use untitled::{PROJECT_EXTENSION, RecoverableProject, UNTITLED, UntitledProjects};
