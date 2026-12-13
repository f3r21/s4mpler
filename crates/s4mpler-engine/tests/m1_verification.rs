//! Seam 1 of ADR-0010: composite M1 scenarios (#42), written from the M1 spec (#22)
//! alone. Each render combines several Pad Settings, Trigger Modes, Voice Modes and
//! Choke Groups; the expected output is derived by hand from generated Chops (constant
//! levels, a ramp, a sine) and the spec's rules.

mod support;

use std::time::Duration;

use s4mpler_engine::{
    Bank, ChokeGroup, FrameCount, OutputFrame, PadEvent, PadId, PadSettings, Pads, RenderSettings,
    SampleRate, StereoBuffer, TriggerMode, Velocity, VoiceMode, render_offline,
};

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);
/// 2 ms at 48 kHz: the longest a fade-out may take.
const FADE_FRAMES: usize = 96;

fn settings(length: usize) -> RenderSettings {
    RenderSettings {
        sample_rate: SAMPLE_RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    }
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pad numbers run from 1 to 16")
}

fn constant(level: f32, length: usize) -> StereoBuffer {
    StereoBuffer::new(SAMPLE_RATE, vec![[level, level]; length])
}

fn press(pad: PadId, at: u64) -> PadEvent {
    PadEvent::Press {
        pad,
        velocity: Velocity::MAX,
        at: OutputFrame(at),
    }
}

fn release(pad: PadId, at: u64) -> PadEvent {
    PadEvent::Release {
        pad,
        at: OutputFrame(at),
    }
}

fn stop(pad: PadId, at: u64) -> PadEvent {
    PadEvent::Stop {
        pad,
        at: OutputFrame(at),
    }
}

fn group(number: u8) -> Option<ChokeGroup> {
    Some(ChokeGroup::new(number).expect("groups run from 1 to 8"))
}

/// A kit spread over three Banks, each Chop a constant level so every sum of Voices is
/// known: A1 (0.01) and C16 (0.02) share Choke Group 3; A3 (0.16 at −20 dB, so 0.016)
/// is in Choke Group 4; A2 (0.04) is Poly; B5 (0.08) is Gate with a 10 ms release.
/// Every Chop lasts 8000 frames.
#[test]
fn m1_ac_16_m1_ac_17_m1_ac_18_m1_ac_30_a_kit_across_banks_renders_as_the_sum_its_voices_should_make()
 {
    let (a1, a2, a3, b5, c16) = (
        pad(Bank::A, 1),
        pad(Bank::A, 2),
        pad(Bank::A, 3),
        pad(Bank::B, 5),
        pad(Bank::C, 16),
    );
    let mut pads = Pads::new();
    for (id, level) in [(a1, 0.01), (a2, 0.04), (a3, 0.16), (b5, 0.08), (c16, 0.02)] {
        pads[id].chop = Some(constant(level, 8_000));
    }
    pads[a1].settings.choke_group = group(3);
    pads[c16].settings.choke_group = group(3);
    pads[a3].settings.choke_group = group(4);
    pads[a3].settings.volume = -20.0;
    pads[a2].settings.voice_mode = VoiceMode::Poly;
    pads[b5].settings.trigger_mode = TriggerMode::Gate;
    pads[b5].settings.release = Duration::from_millis(10);
    let events = [
        press(a1, 0),
        press(a3, 0),
        press(b5, 0),
        press(a2, 1_000),
        press(a2, 2_000),
        // C16 chokes A1, its group 3, and not A3, in group 4.
        press(c16, 3_000),
        // A3 is One-shot: releasing it changes nothing.
        release(a3, 3_500),
        // B5 is Gate: it falls linearly from 0.08 to 0 over 480 frames.
        release(b5, 4_000),
        // Both Poly Voices of A2 stop.
        stop(a2, 5_000),
        // A1 chokes C16 in turn.
        press(a1, 6_000),
    ];

    let output = render_offline(settings(9_000), &pads, &events)
        .expect("rates match")
        .audio;

    // (frames, sum of the steady Voices, what may still be fading out on top of it).
    let segments: [(std::ops::Range<usize>, f32, f32); 10] = [
        (0..1_000, 0.01 + 0.016 + 0.08, 0.0),
        (1_000..2_000, 0.146, 0.0),
        (2_000..3_000, 0.186, 0.0),
        (3_000..3_000 + FADE_FRAMES, 0.016 + 0.08 + 0.08 + 0.02, 0.01),
        (3_096..4_000, 0.196, 0.0),
        (4_480..5_000, 0.016 + 0.08 + 0.02, 0.0),
        (5_000..5_000 + FADE_FRAMES, 0.016 + 0.02, 0.08),
        (5_096..6_000, 0.036, 0.0),
        (6_000..6_000 + FADE_FRAMES, 0.016 + 0.01, 0.02),
        (6_096..8_000, 0.026, 0.0),
    ];
    for (frames, steady, fading) in segments {
        for frame in frames.clone() {
            for (channel, &sample) in output.frames()[frame].iter().enumerate() {
                assert!(
                    sample >= steady - 1e-6 && sample <= steady + fading + 1e-6,
                    "frame {frame} channel {channel}: {sample}, expected {steady} \
                     plus at most {fading} fading out"
                );
            }
        }
    }
    for frame in 4_000..4_480 {
        let into_release = (frame - 4_000) as f32;
        let expected = 0.116 + 0.08 * (1.0 - into_release / 480.0);
        let sample = output.frames()[frame][0];
        assert!(
            (sample - expected).abs() <= 0.08 / 480.0 + 1e-6,
            "frame {frame} of B5's linear release: {sample}, expected {expected}"
        );
    }
    for frame in 8_000..9_000 {
        assert!(
            (output.frames()[frame][0] - 0.01).abs() <= 1e-6,
            "frame {frame}: A3's One-shot Chop has ended, A1 alone sounds"
        );
    }
}

/// A ramp Chop tuned +12 semitones and reversed: it plays from its end to its start at
/// twice the speed, so it lasts half as long (within a frame) and falls by two ramp
/// steps per frame. Hermite interpolation reproduces a straight line exactly, wherever
/// it reads between frames.
#[test]
fn m1_ac_14_m1_ac_15_tune_up_an_octave_and_reverse_play_a_ramp_backwards_at_double_speed() {
    const LENGTH: usize = 4_800;
    let step = 0.9 / LENGTH as f32;
    let ramp = (0..LENGTH)
        .map(|frame| [0.05 + step * frame as f32; 2])
        .collect();
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(StereoBuffer::new(SAMPLE_RATE, ramp));
    pads[a1].settings = PadSettings {
        semitones: 12,
        reverse: true,
        ..PadSettings::default()
    };

    let output = render_offline(settings(LENGTH), &pads, &[press(a1, 0)])
        .expect("rates match")
        .audio;

    let sounding = output
        .frames()
        .iter()
        .rposition(|frame| frame[0] != 0.0)
        .map_or(0, |last| last + 1);
    assert!(
        sounding.abs_diff(LENGTH / 2) <= 1,
        "the reversed Chop at +12 lasts {sounding} frames, half of {LENGTH} within one"
    );
    assert!(
        output.frames()[0][0] >= 0.05 + step * (LENGTH - 3) as f32,
        "it starts at the Chop's end: {}",
        output.frames()[0][0]
    );
    for frame in 1..sounding - 2 {
        let fall = output.frames()[frame - 1][0] - output.frames()[frame][0];
        assert!(
            (fall - 2.0 * step).abs() <= 1e-5,
            "frame {frame} falls by {fall}, two ramp steps are {}",
            2.0 * step
        );
    }
}

/// A Gate Pad set to loop, reverse and −12 semitones, held for five passes of its Chop
/// (a 441 Hz sine whose period doesn't divide its 5000 frames), then released with a
/// 50 ms release: it sounds for the whole hold, no joint jumps further than the 10 ms
/// equal-power crossfade allows, and it falls silent once the release ends.
#[test]
fn m1_ac_16_m1_ac_20_a_held_gate_pad_loops_reversed_and_detuned_without_clicks_until_released() {
    const LENGTH: usize = 5_000;
    const HELD: usize = 40_000;
    const RELEASE: usize = 2_400;
    let sine = (0..LENGTH)
        .map(|frame| {
            let phase = std::f64::consts::TAU * 441.0 * frame as f64 / 48_000.0;
            [(0.5 * phase.sin()) as f32; 2]
        })
        .collect();
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(StereoBuffer::new(SAMPLE_RATE, sine));
    pads[a1].settings = PadSettings {
        semitones: -12,
        reverse: true,
        looping: true,
        trigger_mode: TriggerMode::Gate,
        release: Duration::from_millis(50),
        ..PadSettings::default()
    };
    let events = [press(a1, 0), release(a1, HELD as u64)];

    let output = render_offline(settings(HELD + 2 * RELEASE), &pads, &events)
        .expect("rates match")
        .audio;
    let left: Vec<f32> = output.frames().iter().map(|frame| frame[0]).collect();

    // At half speed the sine is at 220.5 Hz: it moves at most 0.5 · 2π · 220.5 / 48 000
    // ≈ 0.0144 per frame. Crossing two such sines over 10 ms with equal-power gains
    // moves at most √2 times that plus the gains' own slope, about 0.024 in all. The
    // joint without a crossfade jumps by about 0.21.
    let steepest = left[..HELD]
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        steepest <= 0.03,
        "no frame-to-frame jump beyond the crossfade's bound while looping: {steepest}"
    );
    for window in left[..HELD].chunks(2_000) {
        let peak = window.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        assert!(peak > 0.3, "the held Pad keeps sounding: peak {peak}");
    }
    let releasing = left[HELD + RELEASE / 2..HELD + RELEASE]
        .iter()
        .fold(0.0_f32, |peak, s| peak.max(s.abs()));
    assert!(
        releasing <= 0.25 + 1e-3,
        "past half the linear release, the level is at most half: {releasing}"
    );
    assert!(
        left[HELD + RELEASE + 1..].iter().all(|&s| s == 0.0),
        "silent once the 50 ms release has ended"
    );
}
