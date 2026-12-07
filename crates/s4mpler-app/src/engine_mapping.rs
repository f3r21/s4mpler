//! The open Project's Pads as the engine plays them.

use std::collections::BTreeMap;
use std::time::Duration;

use s4mpler_engine::{Pads, StereoBuffer};
use s4mpler_project::{Bank, Chop, PadId, PadSettings, Project};

use crate::SourceAudio;

/// The Chop of each Pad of `project` that holds one.
pub(crate) fn chops_of(project: &Project) -> BTreeMap<PadId, Chop> {
    PadId::all()
        .filter_map(|pad| Some((pad, project.pad(pad).chop?)))
        .collect()
}

/// The engine's id of the Project's Pad `id`.
pub(crate) fn engine_pad(id: PadId) -> s4mpler_engine::PadId {
    let bank = match id.bank() {
        Bank::A => s4mpler_engine::Bank::A,
        Bank::B => s4mpler_engine::Bank::B,
        Bank::C => s4mpler_engine::Bank::C,
        Bank::D => s4mpler_engine::Bank::D,
    };
    s4mpler_engine::PadId::new(bank, id.number()).expect("both number Pads 1 to 16")
}

/// The 64 Pads of `project` as the engine plays them, with each Chop's audio cut from
/// `sources` at its Source's rate.
pub(crate) fn engine_pads(project: &Project, sources: &SourceAudio) -> Pads {
    let mut pads = Pads::new();
    for id in PadId::all() {
        let pad = project.pad(id);
        let engine = &mut pads[engine_pad(id)];
        engine.chop = pad.chop.and_then(|chop| chop_audio(chop, sources));
        engine.settings = engine_settings(&pad.settings);
    }
    pads
}

/// The audio of `chop`, or `None` if its Source has no audio in `sources` or is shorter
/// than the Chop.
fn chop_audio(chop: Chop, sources: &SourceAudio) -> Option<StereoBuffer> {
    let source = sources.get(&chop.source)?;
    let start = usize::try_from(chop.start.0).ok()?;
    let end = usize::try_from(chop.end.0).ok()?;
    let frames = source.frames().get(start..end)?;
    Some(StereoBuffer::new(source.sample_rate(), frames.to_vec()))
}

/// The Pad Settings as the engine plays them.
pub(crate) fn engine_settings(settings: &PadSettings) -> s4mpler_engine::PadSettings {
    use s4mpler_project::{FilterType, TriggerMode, VoiceMode};
    s4mpler_engine::PadSettings {
        volume: settings.volume.decibels(),
        pan: settings.pan.get(),
        semitones: settings.semitones.get(),
        cents: settings.cents.get(),
        attack: duration(settings.attack.get()),
        filter: s4mpler_engine::Filter {
            filter_type: match settings.filter.filter_type {
                FilterType::Off => s4mpler_engine::FilterType::Off,
                FilterType::LowPass => s4mpler_engine::FilterType::LowPass,
                FilterType::HighPass => s4mpler_engine::FilterType::HighPass,
            },
            cutoff: settings.filter.cutoff.get(),
            resonance: settings.filter.resonance.get(),
        },
        reverse: settings.reverse,
        looping: settings.looping,
        trigger_mode: match settings.trigger_mode {
            TriggerMode::OneShot => s4mpler_engine::TriggerMode::OneShot,
            TriggerMode::Gate => s4mpler_engine::TriggerMode::Gate,
        },
        voice_mode: match settings.voice_mode {
            VoiceMode::Mono => s4mpler_engine::VoiceMode::Mono,
            VoiceMode::Poly => s4mpler_engine::VoiceMode::Poly,
        },
        choke_group: s4mpler_engine::ChokeGroup::new(settings.choke_group.get()),
        release: duration(settings.release.get()),
    }
}

/// `seconds`, a time a Project keeps as `f32`, rounded to whole microseconds, so that
/// 10 ms is 480 frames at 48 kHz rather than the 479 its `f32` falls just short of.
fn duration(seconds: f32) -> Duration {
    let micros = (f64::from(seconds) * 1e6).round();
    Duration::from_secs_f64(micros / 1e6)
}
