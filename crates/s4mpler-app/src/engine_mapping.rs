//! The open Project's Pads as the engine plays them.

use std::collections::BTreeMap;
use std::time::Duration;

use s4mpler_engine::{Pads, SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Chop, Hit, PadId, PadSettings, Pattern, Project, ProjectTempo, Repeats, SourceId,
};

use crate::LoadedSource;

/// The Chop of each Pad of `project` that holds one.
pub(crate) fn chops_of(project: &Project) -> BTreeMap<PadId, Chop> {
    PadId::all()
        .filter_map(|pad| Some((pad, project.pad(pad).chop?)))
        .collect()
}

/// The Pad Settings of each Pad of `project`.
pub(crate) fn settings_of(project: &Project) -> BTreeMap<PadId, PadSettings> {
    PadId::all()
        .map(|pad| (pad, project.pad(pad).settings))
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

/// The Project's id of the engine's Pad `id`.
pub(crate) fn project_pad(id: s4mpler_engine::PadId) -> PadId {
    PadId::all()
        .find(|&pad| engine_pad(pad) == id)
        .expect("both have the same 64 Pads")
}

/// The 64 Pads of `project` as the engine plays them at `rate`, with each Chop's audio
/// cut from its Source's copy at that rate, which is converted first where `loaded`
/// holds it at another rate. Takes time and allocates: never on the audio thread.
pub(crate) fn engine_pads_at(
    project: &Project,
    loaded: &mut BTreeMap<SourceId, LoadedSource>,
    rate: SampleRate,
) -> Pads {
    for source in loaded.values_mut() {
        source.convert_to(rate);
    }
    let mut pads = Pads::new();
    for id in PadId::all() {
        let pad = project.pad(id);
        let engine = &mut pads[engine_pad(id)];
        engine.chop = pad.chop.and_then(|chop| chop_audio(chop, loaded));
        engine.settings = engine_settings(&pad.settings);
    }
    pads
}

/// The audio of `chop` at the engine rate, cut from its Source's copy at that rate
/// (the converted copy of the spec, made by rubato); `None` if `loaded` has no audio of
/// its Source.
pub(crate) fn chop_audio(
    chop: Chop,
    loaded: &BTreeMap<SourceId, LoadedSource>,
) -> Option<StereoBuffer> {
    let source = loaded.get(&chop.source)?;
    let playback = &source.playback;
    // A Source frame's place in the copy, to the nearest frame.
    let (from, to) = (
        u64::from(source.audio.sample_rate()),
        u64::from(playback.sample_rate().hz()),
    );
    let at = |frame: u64| usize::try_from((frame * to + from / 2) / from.max(1)).ok();
    let length = playback.frames().len();
    let (start, end) = (at(chop.start.0)?.min(length), at(chop.end.0)?.min(length));
    let frames = playback.frames().get(start..end)?;
    Some(StereoBuffer::new(playback.sample_rate(), frames.to_vec()))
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

/// The Project Tempo as the engine plays it.
pub(crate) fn engine_tempo(tempo: ProjectTempo) -> s4mpler_engine::ProjectTempo {
    s4mpler_engine::ProjectTempo::from_tenths(tempo.tenths())
        .expect("both tempos go from 40 to 250 BPM")
}

/// The repeats of a Song Entry as the engine plays them.
pub(crate) fn engine_repeats(repeats: Repeats) -> s4mpler_engine::Repeats {
    s4mpler_engine::Repeats::new(repeats.get()).expect("both repeat 1 to 99 times")
}

/// `pattern` as the engine plays it. Allocates: never on the audio thread.
pub(crate) fn engine_pattern(pattern: &Pattern) -> s4mpler_engine::Pattern {
    use s4mpler_engine::{Bars, Swing, SwingAmount};
    use s4mpler_project::{SwingResolution, TimeSignature};
    let time_signature = match pattern.time_signature {
        TimeSignature::ThreeFour => s4mpler_engine::TimeSignature::ThreeFour,
        TimeSignature::FourFour => s4mpler_engine::TimeSignature::FourFour,
        TimeSignature::FiveFour => s4mpler_engine::TimeSignature::FiveFour,
        TimeSignature::SixEight => s4mpler_engine::TimeSignature::SixEight,
        TimeSignature::SevenEight => s4mpler_engine::TimeSignature::SevenEight,
    };
    let hits = pattern.hits.iter().map(engine_hit).collect();
    let bars = Bars::new(pattern.bars.get()).expect("both Patterns have 1 to 4 bars");
    let swing = Swing {
        amount: SwingAmount::new(pattern.swing.amount.get()).expect("both Swings go from 50 to 75"),
        resolution: match pattern.swing.resolution {
            SwingResolution::Eighth => s4mpler_engine::SwingResolution::Eighth,
            SwingResolution::Sixteenth => s4mpler_engine::SwingResolution::Sixteenth,
        },
    };
    s4mpler_engine::Pattern::new(bars, time_signature, hits)
        .expect("a Project's Hits are inside their Pattern, at most one per Pad and tick")
        .with_swing(swing)
}

/// `hit` as the engine plays it.
pub(crate) fn engine_hit(hit: &Hit) -> s4mpler_engine::Hit {
    use s4mpler_engine::{Tick, TickCount, Velocity};
    s4mpler_engine::Hit {
        tick: Tick(hit.tick.0),
        pad: engine_pad(hit.pad),
        velocity: Velocity::new(hit.velocity.get()).expect("both velocities go from 1 to 127"),
        length: TickCount(hit.length.0),
    }
}

/// `seconds`, a time a Project keeps as `f32`, rounded to whole microseconds, so that
/// 10 ms is 480 frames at 48 kHz rather than the 479 its `f32` falls just short of.
fn duration(seconds: f32) -> Duration {
    let micros = (f64::from(seconds) * 1e6).round();
    Duration::from_secs_f64(micros / 1e6)
}
