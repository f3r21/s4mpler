//! The SFZ file of a Chop Files Export: one region per Chop File, with its Pad's Pad Settings.

use std::fmt::Write as _;

use s4mpler_project::{FilterType, PadId, PadSettings, Resonance, TriggerMode, VoiceMode};

use crate::midi::midi_key;

/// The lowest `volume` an SFZ region takes, in dB.
const MIN_VOLUME: f32 = -144.0;

/// The SFZ file of `regions`, each a Pad, its Pad Settings and the name of its Chop File, in
/// the order given: one `<region>` line each, that plays the file on the Pad's MIDI note
/// (36 + Bank index × 16 + Pad index, as in the MIDI file Export) at its pitch, with the Pad
/// Settings as these opcodes:
///
/// - `volume` in dB, down to −144 dB, which a silent Pad gets; `pan`, `transpose` (semitones),
///   `tune` (cents), `ampeg_attack` and `ampeg_release` (seconds) as the Pad keeps them;
/// - for a Pad whose filter is on, `fil_type` (`lpf_2p` or `hpf_2p`), `cutoff` in Hz and
///   `resonance` in dB, from the resonance's Q;
/// - `loop_mode`: `loop_continuous` for a looping Pad, otherwise `one_shot` for a One-shot Pad
///   and `no_loop` for a Gate Pad;
/// - `direction=reverse` for a reversed Pad, `group` and `off_by` with the Choke Group's number
///   for a Pad in one, and `polyphony=1` for a Mono Pad.
///
/// `direction` and `off_by` are SFZ v2 and ARIA opcodes, which some players ignore. A region with
/// `off_by` its own `group` also cuts its own Voices, which SFZ has no way to leave out, so a
/// Poly Pad in a Choke Group plays as a Mono one in an SFZ player.
pub fn sfz_file(regions: impl IntoIterator<Item = (PadId, PadSettings, String)>) -> String {
    let mut file = String::new();
    for (pad, settings, sample) in regions {
        region(&mut file, pad, &settings, &sample).expect("writing to a String does not fail");
    }
    file
}

/// Appends the `<region>` line of `sample` on `pad` with `settings` to `file`.
fn region(file: &mut String, pad: PadId, settings: &PadSettings, sample: &str) -> std::fmt::Result {
    let key = midi_key(pad);
    write!(
        file,
        "<region> sample={sample} key={key} pitch_keycenter={key}"
    )?;
    write!(
        file,
        " volume={} pan={} transpose={} tune={}",
        settings.volume.decibels().max(MIN_VOLUME),
        settings.pan.get(),
        settings.semitones.get(),
        settings.cents.get(),
    )?;
    write!(
        file,
        " ampeg_attack={} ampeg_release={}",
        settings.attack.get(),
        settings.release.get(),
    )?;
    let filter = &settings.filter;
    let fil_type = match filter.filter_type {
        FilterType::Off => None,
        FilterType::LowPass => Some("lpf_2p"),
        FilterType::HighPass => Some("hpf_2p"),
    };
    if let Some(fil_type) = fil_type {
        write!(
            file,
            " fil_type={fil_type} cutoff={} resonance={}",
            filter.cutoff.get(),
            resonance_db(filter.resonance),
        )?;
    }
    let loop_mode = match (settings.looping, settings.trigger_mode) {
        (true, _) => "loop_continuous",
        (false, TriggerMode::OneShot) => "one_shot",
        (false, TriggerMode::Gate) => "no_loop",
    };
    write!(file, " loop_mode={loop_mode}")?;
    if settings.reverse {
        write!(file, " direction=reverse")?;
    }
    let choke_group = settings.choke_group.get();
    if choke_group != 0 {
        write!(file, " group={choke_group} off_by={choke_group}")?;
    }
    if settings.voice_mode == VoiceMode::Mono {
        write!(file, " polyphony=1")?;
    }
    writeln!(file)
}

/// `resonance` as SFZ's `resonance` gives it: 20·log10(Q) dB, with Q from 1/√2 (Butterworth) at
/// 0 % up to 10 at 100 %, as the engine's filter maps it (M1), and 0 where that is negative: 0
/// to 20 dB.
fn resonance_db(resonance: Resonance) -> f32 {
    let butterworth = std::f64::consts::FRAC_1_SQRT_2;
    let q = butterworth + (10.0 - butterworth) * f64::from(resonance.get()) / 100.0;
    (20.0 * q.log10()).max(0.0) as f32
}
