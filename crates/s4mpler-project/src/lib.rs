//! The s4mpler domain model: a Project with its Sources, Chops and the Pad Settings of
//! its 64 Pads, its Patterns with their Hits, the Song and the Project Tempo, every edit
//! as an undoable command, and `project.json` (ADR-0006).
//!
//! No audio, no UI and no file copying live here: the importer copies Source files into
//! the Project's `sources/` folder and adds them with [`Edit::AddSource`].

mod history;
mod overdub;
mod pad;
mod pattern;
mod project;
mod song;
mod source;
mod untitled;

pub use history::{HISTORY_DEPTH, OpenProject};
pub use overdub::{PadPress, PatternTime, Quantize};
pub use pad::{
    Attack, Bank, Cents, ChokeGroup, Cutoff, Filter, FilterType, OutOfRange, PADS_PER_BANK, Pad,
    PadId, PadSettings, Pan, Release, Resonance, Semitones, TriggerMode, UnknownPad, VoiceMode,
    Volume,
};
pub use pattern::{
    Bars, Hit, Pattern, PatternId, ProjectTempo, Swing, SwingAmount, SwingResolution, Ticks,
    TimeSignature, Velocity,
};
pub use project::{
    Applied, Edit, EditError, MAX_HIT_LENGTH, MAX_PATTERNS, MAX_SONG_ENTRIES, Project,
    ProjectFileError, SCHEMA_VERSION,
};
pub use song::{Repeats, SongEntry};
pub use source::{
    Channels, Chop, ContentHash, Source, SourceFrames, SourceId, UnsupportedChannels,
};
pub use untitled::{PROJECT_EXTENSION, RecoverableProject, UNTITLED, UntitledProjects};
