//! Real-time playback engine of s4mpler: Voices, Pads, Patterns, the Song, the Metronome and
//! offline render.
//!
//! No I/O, no UI and no device code live here (see `docs/specs/v1-overview.md`).
//! [`Engine::process`] is the one processing entry point: the audio device
//! callback and offline render both call it.

// The nightly RTSan job marks engine processing as non-blocking (ADR-0005).
#![cfg_attr(s4mpler_rtsan, feature(sanitize))]

mod audio;
mod engine;
mod handover;
mod metronome;
mod pad;
mod pattern;
mod render;
mod report;
mod song;
mod test_sound;

pub use audio::{FrameCount, OutputFrame, SampleRate, StereoBuffer};
pub use engine::{Engine, EngineError, MAX_VOICES};
pub use metronome::Metronome;
pub use pad::{
    Bank, ChokeGroup, Filter, FilterType, PAD_COUNT, PADS_PER_BANK, Pad, PadId, PadSettings, Pads,
    TriggerMode, VoiceMode,
};
pub use pattern::{
    Bars, Hit, Pattern, PatternError, PatternTime, ProjectTempo, Swing, SwingAmount,
    SwingResolution, Tick, TickCount, TimeSignature, Velocity,
};
pub use render::{
    MAX_MIXDOWN_TAIL, OfflineRender, PadEvent, RenderSettings, render_mixdown, render_offline,
    render_pattern_offline,
};
pub use report::{
    DroppedPresses, EngineMonitor, PlaybackPosition, PlaybackReport, PlaybackStage, PressAction,
    PressReport,
};
pub use song::{Repeats, Song, SongEntry, SongProgress};
pub use test_sound::test_sound;
