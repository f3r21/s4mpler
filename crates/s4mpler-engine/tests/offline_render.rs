//! Seam 1 of ADR-0010: offline render compared with golden WAV files.

mod support;

use std::time::Duration;

use s4mpler_engine::{
    Bank, ChokeGroup, Filter, FilterType, FrameCount, OutputFrame, PadEvent, PadId, PadSettings,
    Pads, RenderSettings, SampleRate, StereoBuffer, TriggerMode, Velocity, VoiceMode,
    render_offline, test_sound,
};
use support::{assert_matches_golden, in_child_process, run_in_child_process};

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

/// A Chop of `length` frames of `level` on both channels.
fn constant(level: f32, length: usize) -> StereoBuffer {
    StereoBuffer::new(SAMPLE_RATE, vec![[level, level]; length])
}

/// A Chop of `length` frames whose first frame is 1 and whose others are silent.
fn impulse(length: usize) -> StereoBuffer {
    let mut frames = vec![[0.0, 0.0]; length];
    frames[0] = [1.0, 1.0];
    StereoBuffer::new(SAMPLE_RATE, frames)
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

#[test]
fn m0_ac_06_pad_event_at_frame_0_matches_golden() {
    let mut pads = Pads::new();
    pads[pad(Bank::A, 1)].chop = Some(test_sound());
    let events = [press(pad(Bank::A, 1), 0)];

    let output = render_offline(settings(100 * 128), &pads, &events)
        .expect("rates match")
        .audio;

    assert_matches_golden("m0_ac_06_pad_event_at_frame_0", &output, 1e-6);
}

#[test]
fn m1_ac_11_a_press_starts_a_voice_in_the_next_rendered_buffer() {
    let mut pads = Pads::new();
    pads[pad(Bank::C, 7)].chop = Some(impulse(16));
    // The press arrives between two buffers of 128 frames.
    let events = [press(pad(Bank::C, 7), 256)];

    let output = render_offline(settings(512), &pads, &events)
        .expect("rates match")
        .audio;

    for (frame, &[left, right]) in output.frames().iter().enumerate() {
        let expected = if frame == 256 { 1.0 } else { 0.0 };
        assert_eq!((left, right), (expected, expected), "frame {frame}");
    }
}

#[test]
fn m1_ac_11_a_pad_without_a_chop_stays_silent() {
    let mut pads = Pads::new();
    pads[pad(Bank::A, 1)].chop = Some(constant(0.5, 1024));
    let events = [press(pad(Bank::A, 2), 0), press(pad(Bank::D, 16), 100)];

    let output = render_offline(settings(1024), &pads, &events)
        .expect("rates match")
        .audio;

    assert!(
        output
            .frames()
            .iter()
            .flatten()
            .all(|&sample| sample == 0.0),
        "pressing Pads without a Chop played something"
    );
}

#[test]
fn m1_ac_16_a_held_gate_pad_sounds_and_enters_release_when_released() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 48_000));
    pads[a1].settings.trigger_mode = TriggerMode::Gate;
    // 10 ms: 480 frames at 48 kHz.
    pads[a1].settings.release = Duration::from_millis(10);
    let events = [press(a1, 0), release(a1, 1000)];

    let output = render_offline(settings(2000), &pads, &events)
        .expect("rates match")
        .audio;

    let left = |frame: usize| output.frames()[frame][0];
    for frame in 0..=1000 {
        assert_eq!(left(frame), 0.5, "frame {frame}, while held");
    }
    // Halfway through the release, the level has fallen linearly to half.
    assert!(
        (left(1240) - 0.25).abs() <= 1e-6,
        "frame 1240: {}",
        left(1240)
    );
    assert!(
        left(1239) > left(1240) && left(1240) > left(1241),
        "release falls"
    );
    for frame in 1480..2000 {
        assert_eq!(left(frame), 0.0, "frame {frame}, after the release");
    }
}

#[test]
fn m1_ac_16_releasing_a_one_shot_pad_does_not_change_its_voice() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 48_000));
    pads[a1].settings.trigger_mode = TriggerMode::OneShot;
    pads[a1].settings.release = Duration::from_millis(10);
    let events = [press(a1, 0), release(a1, 1000)];

    let output = render_offline(settings(2000), &pads, &events)
        .expect("rates match")
        .audio;

    for (frame, &[left, right]) in output.frames().iter().enumerate() {
        assert_eq!((left, right), (0.5, 0.5), "frame {frame}");
    }
}

/// Fails unless every frame of `output` in `frames` is `level` on both channels,
/// within rounding.
fn assert_level(output: &StereoBuffer, frames: std::ops::Range<usize>, level: f32, what: &str) {
    for frame in frames {
        for (channel, sample) in output.frames()[frame].into_iter().enumerate() {
            assert!(
                (sample - level).abs() <= 1e-6,
                "{what}: frame {frame}, channel {channel} is {sample}, not {level}"
            );
        }
    }
}

#[test]
fn m1_ac_17_pressing_a_sounding_mono_pad_fades_its_voice_and_starts_a_new_one() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 48_000));
    pads[a1].settings.voice_mode = VoiceMode::Mono;
    let events = [press(a1, 0), press(a1, 1000)];

    let output = render_offline(settings(4000), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 0..1000, 0.5, "one Voice");
    assert!(
        output.frames()[1000][0] > 0.5,
        "the old Voice still sounds, fading, as the new one starts"
    );
    assert_level(
        &output,
        1000 + FADE_FRAMES..4000,
        0.5,
        "the new Voice alone",
    );
}

#[test]
fn m1_ac_17_pressing_a_sounding_poly_pad_layers_both_voices() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.25, 48_000));
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    let events = [press(a1, 0), press(a1, 1000)];

    let output = render_offline(settings(4000), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 0..1000, 0.25, "one Voice");
    assert_level(&output, 1000..4000, 0.5, "both Voices");
}

#[test]
fn m1_ac_18_starting_a_pad_fades_the_other_pads_of_its_choke_group_only() {
    let (closed_hat, open_hat, other_group, no_group) = (
        pad(Bank::A, 2),
        pad(Bank::B, 5),
        pad(Bank::A, 3),
        pad(Bank::A, 4),
    );
    let mut pads = Pads::new();
    for (pad, level, group) in [
        (open_hat, 0.125, ChokeGroup::new(1)),
        (closed_hat, 0.25, ChokeGroup::new(1)),
        (other_group, 0.0625, ChokeGroup::new(2)),
        (no_group, 0.03125, None),
    ] {
        pads[pad].chop = Some(constant(level, 48_000));
        pads[pad].settings.choke_group = group;
    }
    let events = [
        press(open_hat, 0),
        press(other_group, 0),
        press(no_group, 0),
        press(closed_hat, 1000),
    ];

    let output = render_offline(settings(4000), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(
        &output,
        0..1000,
        0.125 + 0.0625 + 0.03125,
        "before the choke",
    );
    assert_level(
        &output,
        1000 + FADE_FRAMES..4000,
        0.25 + 0.0625 + 0.03125,
        "the open hat choked, the others still sounding",
    );
}

#[test]
fn m1_ac_30_a_stop_pad_event_fades_every_voice_of_that_pad() {
    let (stopped, other) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let mut pads = Pads::new();
    pads[stopped].chop = Some(constant(0.25, 48_000));
    pads[stopped].settings.voice_mode = VoiceMode::Poly;
    pads[other].chop = Some(constant(0.125, 48_000));
    let events = [
        press(stopped, 0),
        press(stopped, 10),
        press(other, 0),
        PadEvent::Stop {
            pad: stopped,
            at: OutputFrame(1000),
        },
    ];

    let output = render_offline(settings(4000), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 10..1000, 0.25 + 0.25 + 0.125, "all three Voices");
    assert_level(
        &output,
        1000 + FADE_FRAMES..4000,
        0.125,
        "the other Pad alone",
    );
}

/// All 64 Pads, Poly, each holding a long Chop at its own level: Pad `n` of
/// [`PadId::all`], counting from 0, at `(n + 1) / 4096`. Every sum of these levels
/// is exact in `f32`, so the output tells which Voices sound.
fn pads_at_distinct_levels() -> Pads {
    let mut pads = Pads::new();
    for (n, pad) in PadId::all().enumerate() {
        pads[pad].chop = Some(constant((n + 1) as f32 / 4096.0, 48_000));
        pads[pad].settings.voice_mode = VoiceMode::Poly;
    }
    pads
}

/// Presses all 64 Pads, one per frame, in reverse order: D16 at frame 0, so D16's
/// Voice is the oldest, and A1 at frame 63.
fn press_all_pads_from_d16() -> Vec<PadEvent> {
    let all: Vec<PadId> = PadId::all().collect();
    all.iter()
        .rev()
        .enumerate()
        .map(|(frame, &pad)| press(pad, frame as u64))
        .collect()
}

#[test]
fn m1_ac_19_a_65th_voice_stops_the_oldest_voice_when_none_is_in_release() {
    let pads = pads_at_distinct_levels();
    let mut events = press_all_pads_from_d16();
    events.push(press(pad(Bank::A, 1), 100));

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    // Levels 1 to 64, in 4096ths, sum to 2080.
    assert_level(&output, 64..100, 2080.0 / 4096.0, "64 Voices");
    // D16 (64) stopped, a second Voice of A1 (1) added.
    assert_level(
        &output,
        100 + FADE_FRAMES..400,
        2017.0 / 4096.0,
        "after the 65th press",
    );
}

/// Fails unless no frame of `output` in `frames` differs from the frame before it by
/// more than `step` on either channel, within rounding.
fn assert_max_step(output: &StereoBuffer, frames: std::ops::Range<usize>, step: f32, what: &str) {
    for frame in frames {
        let [before, now] = [output.frames()[frame - 1], output.frames()[frame]];
        for channel in 0..2 {
            let jump = (now[channel] - before[channel]).abs();
            assert!(
                jump <= step + 1e-6,
                "{what}: frame {frame}, channel {channel} jumps by {jump}, more than {step}"
            );
        }
    }
}

#[test]
fn m1_ac_19_a_stolen_voice_fades_out_within_2_ms() {
    let pads = pads_at_distinct_levels();
    let mut events = press_all_pads_from_d16();
    events.push(press(pad(Bank::A, 1), 100));

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    // From frame 100, D16's Voice (64) falls by at most 1/96 of its level per frame,
    // while the new Voice of A1 (1) starts at full level.
    assert_max_step(
        &output,
        100..400,
        (64.0 / FADE_FRAMES as f32 + 1.0) / 4096.0,
        "D16 fading out",
    );
    // The stolen Voice is gone after 2 ms: 64 Voices sound again.
    assert_level(
        &output,
        100 + FADE_FRAMES..400,
        2017.0 / 4096.0,
        "after the fade",
    );
}

#[test]
fn m1_ac_19_voices_stolen_in_turn_each_fade_without_exceeding_the_limit_after_2_ms() {
    let pads = pads_at_distinct_levels();
    let mut events = press_all_pads_from_d16();
    // Three more presses of A1, 10 frames apart: they steal D16 (64), D15 (63) and
    // D14 (62), the oldest Voices, each while the one before still fades.
    events.extend([100, 110, 120].map(|at| press(pad(Bank::A, 1), at)));

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    assert_max_step(
        &output,
        100..400,
        ((64.0 + 63.0 + 62.0) / FADE_FRAMES as f32 + 1.0) / 4096.0,
        "three stolen Voices fading out",
    );
    assert_level(
        &output,
        120 + FADE_FRAMES..400,
        (2080.0 - 64.0 - 63.0 - 62.0 + 3.0) / 4096.0,
        "64 Voices after the fades",
    );
}

#[test]
fn m1_ac_19_a_65th_voice_stops_the_oldest_voice_in_release_first() {
    let mut pads = pads_at_distinct_levels();
    let all: Vec<PadId> = PadId::all().collect();
    for &pad in &all {
        pads[pad].settings.trigger_mode = TriggerMode::Gate;
        // 48 000 frames.
        pads[pad].settings.release = Duration::from_secs(1);
    }
    // Pads 10 (level 11) and 20 (level 21) enter release at frame 80; Pad 20 was
    // pressed at frame 43, before Pad 10 at frame 53, so it is the oldest in release.
    let mut events = press_all_pads_from_d16();
    events.extend([
        release(all[10], 80),
        release(all[20], 80),
        press(pad(Bank::A, 1), 100),
    ]);

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    // Once Pad 20's stolen Voice has faded, 2 ms after frame 100, Pad 10's Voice is
    // 116 frames into its release, at 1 - 116 / 48000.
    let after_fade = 100 + FADE_FRAMES;
    let expected = (2080.0 - 21.0 - 11.0 * 116.0 / 48_000.0 + 1.0) / 4096.0;
    assert_level(
        &output,
        after_fade..after_fade + 1,
        expected,
        "after the 65th press",
    );
}

fn set_chop(pad: PadId, chop: StereoBuffer, at: u64) -> PadEvent {
    PadEvent::SetChop {
        pad,
        chop: Some(chop),
        at: OutputFrame(at),
    }
}

/// Fails unless the one Chop that `events` replace under sounding Voices comes back
/// from the engine once, right after its last Voice has faded out: none is back after
/// rendering up to `faded`, the first frame after the fade, and it is back one frame
/// later and still the only one after `length` frames.
fn assert_old_chop_comes_back_at(pads: &Pads, events: &[PadEvent], faded: usize, length: usize) {
    let released = |length| released_by(pads, events, length);
    assert_eq!(released(faded), 0, "back before its last Voice faded out");
    assert_eq!(
        released(faded + 1),
        1,
        "not back once its last Voice faded out"
    );
    assert_eq!(released(length), 1, "Chops back by the end of the render");
}

/// How many replaced Chops the engine has handed back after rendering `length` frames
/// of `pads` with `events`.
fn released_by(pads: &Pads, events: &[PadEvent], length: usize) -> usize {
    render_offline(settings(length), pads, events)
        .expect("rates match")
        .released_chops
}

#[test]
fn issue_48_a_chop_replaced_under_sounding_voices_fades_them_within_2_ms() {
    let replaced = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[replaced].chop = Some(constant(0.25, 48_000));
    pads[replaced].settings.voice_mode = VoiceMode::Poly;
    let events = [
        press(replaced, 0),
        press(replaced, 0),
        set_chop(replaced, constant(0.125, 48_000), 100),
        press(replaced, 300),
    ];

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 0..100, 0.5, "two Voices of the old Chop");
    // The two Voices fall together from 0.5 to silence over 96 frames.
    assert_max_step(
        &output,
        100..300,
        0.5 / FADE_FRAMES as f32,
        "the old Chop fading out",
    );
    assert_level(&output, 100 + FADE_FRAMES..300, 0.0, "after the fade");
    assert_level(&output, 300..400, 0.125, "a new press plays the new Chop");
    assert_old_chop_comes_back_at(&pads, &events, 100 + FADE_FRAMES, 400);
}

#[test]
fn issue_48_a_stolen_voice_keeps_fading_with_its_chop_when_that_chop_is_replaced() {
    let pads = pads_at_distinct_levels();
    let d16 = pad(Bank::D, 16);
    let mut events = press_all_pads_from_d16();
    // A1 steals D16's Voice (64) at frame 100; D16's Chop is replaced halfway
    // through its fade, then D16 is pressed again once it has faded.
    events.extend([
        press(pad(Bank::A, 1), 100),
        set_chop(d16, constant(0.5, 48_000), 150),
        press(d16, 300),
    ]);

    let output = render_offline(settings(400 + FADE_FRAMES), &pads, &events)
        .expect("rates match")
        .audio;

    // The fade goes on through frame 150 with the old Chop, as it began.
    assert_max_step(
        &output,
        100..300,
        (64.0 / FADE_FRAMES as f32 + 1.0) / 4096.0,
        "D16's stolen Voice fading out",
    );
    assert_level(
        &output,
        100 + FADE_FRAMES..300,
        2017.0 / 4096.0,
        "after the fade",
    );
    // The new press of D16 plays the new Chop and steals D15's Voice (63).
    assert_level(
        &output,
        300 + FADE_FRAMES..400 + FADE_FRAMES,
        (2017.0 - 63.0) / 4096.0 + 0.5,
        "D16 playing its new Chop",
    );
    assert_old_chop_comes_back_at(&pads, &events, 100 + FADE_FRAMES, 400 + FADE_FRAMES);
}

#[test]
fn issue_48_stealing_a_voice_that_plays_a_replaced_chop_lets_it_finish_its_fade() {
    let pads = pads_at_distinct_levels();
    let d16 = pad(Bank::D, 16);
    let mut events = press_all_pads_from_d16();
    // D16's Chop is replaced at frame 100, so its Voice (64) fades out with the old
    // one; at frame 120 A1 needs a 65th Voice and steals it, the only one fading.
    events.extend([
        set_chop(d16, constant(0.5, 48_000), 100),
        press(pad(Bank::A, 1), 120),
    ]);

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    assert_max_step(
        &output,
        100..400,
        (64.0 / FADE_FRAMES as f32 + 1.0) / 4096.0,
        "D16's Voice fading out with its old Chop",
    );
    assert_level(
        &output,
        100 + FADE_FRAMES..400,
        2017.0 / 4096.0,
        "after the fade",
    );
    assert_old_chop_comes_back_at(&pads, &events, 100 + FADE_FRAMES, 400);
}

#[test]
fn issue_48_a_replaced_chop_comes_back_only_after_its_last_voice_has_faded() {
    let pads = pads_at_distinct_levels();
    let d16 = pad(Bank::D, 16);
    let mut events = press_all_pads_from_d16();
    // Pressing D16 again at frame 64 needs a 65th Voice: it steals D16's first Voice,
    // which fades out with the old Chop over frames 64 to 160. D16's Chop is replaced
    // 1 ms later, at frame 112, so its second Voice fades out over frames 112 to 208.
    events.extend([press(d16, 64), set_chop(d16, constant(0.5, 48_000), 112)]);

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    // From frame 65, past the second Voice's start, both of D16's Voices (64) fall by
    // at most 1/96 of their level per frame.
    assert_max_step(
        &output,
        65..400,
        2.0 * 64.0 / FADE_FRAMES as f32 / 4096.0,
        "D16's two Voices fading out",
    );
    assert_level(
        &output,
        112 + FADE_FRAMES..400,
        (2080.0 - 64.0) / 4096.0,
        "after both fades",
    );
    assert_old_chop_comes_back_at(&pads, &events, 112 + FADE_FRAMES, 400);
}

#[test]
fn issue_48_taking_a_chop_away_under_sounding_voices_fades_them_within_2_ms() {
    let emptied = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[emptied].chop = Some(constant(0.25, 48_000));
    pads[emptied].settings.voice_mode = VoiceMode::Poly;
    let events = [
        press(emptied, 0),
        press(emptied, 0),
        PadEvent::SetChop {
            pad: emptied,
            chop: None,
            at: OutputFrame(100),
        },
        press(emptied, 300),
    ];

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 0..100, 0.5, "two Voices of the Chop");
    assert_max_step(
        &output,
        100..400,
        0.5 / FADE_FRAMES as f32,
        "the Chop fading out",
    );
    assert_level(
        &output,
        100 + FADE_FRAMES..400,
        0.0,
        "after the fade, and a press of the Pad without a Chop",
    );
    assert_old_chop_comes_back_at(&pads, &events, 100 + FADE_FRAMES, 400);
}

#[test]
fn issue_48_a_pad_replaced_twice_during_one_fade_hands_back_each_chop_after_its_own_voices() {
    let replaced = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[replaced].chop = Some(constant(0.25, 48_000));
    pads[replaced].settings.voice_mode = VoiceMode::Poly;
    // The first Chop's Voice fades out over frames 100 to 196. The second Chop's
    // Voice starts at frame 120 and fades out over frames 150 to 246, when the third
    // Chop replaces it.
    let events = [
        press(replaced, 0),
        set_chop(replaced, constant(0.125, 48_000), 100),
        press(replaced, 120),
        set_chop(replaced, constant(0.0625, 48_000), 150),
        press(replaced, 300),
    ];

    let output = render_offline(settings(400), &pads, &events)
        .expect("rates match")
        .audio;

    assert_level(&output, 0..100, 0.25, "the first Chop");
    // From frame 121, past the second Chop's Voice's start, both Voices fall by at
    // most 1/96 of their level per frame.
    assert_max_step(
        &output,
        121..300,
        (0.25 + 0.125) / FADE_FRAMES as f32,
        "both Voices fading out",
    );
    assert_level(&output, 150 + FADE_FRAMES..300, 0.0, "after both fades");
    assert_level(
        &output,
        300..400,
        0.0625,
        "a new press plays the third Chop",
    );
    let first_faded = 100 + FADE_FRAMES;
    let second_faded = 150 + FADE_FRAMES;
    assert_eq!(
        released_by(&pads, &events, first_faded),
        0,
        "back too early"
    );
    assert_eq!(
        released_by(&pads, &events, first_faded + 1),
        1,
        "the first Chop is not back once its Voice faded out"
    );
    assert_eq!(
        released_by(&pads, &events, second_faded),
        1,
        "the second Chop is back before its Voice faded out"
    );
    assert_eq!(
        released_by(&pads, &events, second_faded + 1),
        2,
        "the second Chop is not back once its Voice faded out"
    );
    assert_eq!(released_by(&pads, &events, 400), 2, "Chops back by the end");
}

/// A Chop of `length` frames of a sine at `frequency` Hz and amplitude 0.5, the same
/// on both channels.
fn sine(frequency: f64, length: usize) -> StereoBuffer {
    let frames = (0..length)
        .map(|n| {
            let phase = std::f64::consts::TAU * frequency * n as f64 / f64::from(SAMPLE_RATE.hz());
            [(0.5 * phase.sin()) as f32; 2]
        })
        .collect();
    StereoBuffer::new(SAMPLE_RATE, frames)
}

/// Renders `length` frames of one press of A1 at frame 0, the Pad holding `chop` and
/// the Pad Settings that `change` makes.
fn render_one_press(
    chop: StereoBuffer,
    length: usize,
    change: impl FnOnce(&mut PadSettings),
) -> StereoBuffer {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(chop);
    change(&mut pads[a1].settings);
    render_offline(settings(length), &pads, &[press(a1, 0)])
        .expect("rates match")
        .audio
}

#[test]
fn m1_ac_14_volume_scales_the_chop_by_its_gain_in_decibels() {
    // −20 dB is a gain of 0.1.
    let output = render_one_press(constant(0.5, 1000), 1000, |settings| {
        settings.volume = -20.0;
    });

    assert_level(&output, 0..1000, 0.05, "0.5 at −20 dB");
}

#[test]
fn m1_ac_14_volume_minus_infinity_is_silent() {
    let output = render_one_press(constant(0.5, 1000), 1000, |settings| {
        settings.volume = f32::NEG_INFINITY;
    });

    assert_level(&output, 0..1000, 0.0, "silent volume");
}

#[test]
fn m1_ac_14_volume_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.volume = 6.0;
    });

    assert_matches_golden("m1_ac_14_volume", &output, 1e-5);
}

/// Fails unless every frame of `output` in `frames` is `[left, right]`, within
/// rounding.
fn assert_stereo(output: &StereoBuffer, frames: std::ops::Range<usize>, expected: [f32; 2]) {
    for frame in frames {
        let actual = output.frames()[frame];
        assert!(
            (actual[0] - expected[0]).abs() <= 1e-6 && (actual[1] - expected[1]).abs() <= 1e-6,
            "frame {frame} is {actual:?}, not {expected:?}"
        );
    }
}

#[test]
fn m1_ac_14_pan_turns_down_the_opposite_channel_and_keeps_the_centre_at_full_level() {
    let centre = render_one_press(constant(0.5, 100), 100, |_| {});
    let right_50 = render_one_press(constant(0.5, 100), 100, |settings| settings.pan = 50);
    let left_100 = render_one_press(constant(0.5, 100), 100, |settings| settings.pan = -100);

    assert_stereo(&centre, 0..100, [0.5, 0.5]);
    assert_stereo(&right_50, 0..100, [0.25, 0.5]);
    assert_stereo(&left_100, 0..100, [0.5, 0.0]);
}

#[test]
fn m1_ac_14_pan_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| settings.pan = -30);

    assert_matches_golden("m1_ac_14_pan", &output, 1e-5);
}

/// The frames of `output` up to its last frame that isn't silent.
fn sounding_frames(output: &StereoBuffer) -> usize {
    output
        .frames()
        .iter()
        .rposition(|&frame| frame != [0.0, 0.0])
        .map_or(0, |last| last + 1)
}

#[test]
fn m1_ac_15_tune_up_12_semitones_plays_a_1_s_chop_in_half_a_second() {
    let output = render_one_press(constant(0.5, 48_000), 48_000, |settings| {
        settings.semitones = 12;
    });

    let length = sounding_frames(&output);
    assert!(
        length.abs_diff(24_000) <= 1,
        "the Chop lasted {length} frames, not 24 000"
    );
}

#[test]
fn m1_ac_14_tune_down_12_semitones_plays_the_sine_an_octave_lower() {
    // 480 Hz is 100 frames per period at 48 kHz; an octave down it is 240 Hz.
    let output = render_one_press(sine(480.0, 4800), 9600, |settings| {
        settings.semitones = -12;
    });

    let expected = |frame: usize| {
        (0.5 * (std::f64::consts::TAU * 240.0 * frame as f64 / 48_000.0).sin()) as f32
    };
    // Frames 0 and the last 2 depend on the Chop's edges; between them, the
    // interpolation follows the sine.
    for frame in 2..9596 {
        let sample = output.frames()[frame][0];
        assert!(
            (sample - expected(frame)).abs() <= 1e-4,
            "frame {frame} is {sample}, the sine is at {}",
            expected(frame)
        );
    }
}

#[test]
fn m1_ac_14_tune_100_cents_is_one_semitone() {
    let cents = render_one_press(sine(440.0, 4800), 4800, |settings| settings.cents = 100);
    let semitone = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.semitones = 1;
    });

    for (frame, (a, b)) in cents.frames().iter().zip(semitone.frames()).enumerate() {
        assert!(
            (a[0] - b[0]).abs() <= 1e-6,
            "frame {frame}: {a:?} and {b:?}"
        );
    }
}

#[test]
fn m1_ac_14_tune_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.semitones = -5;
        settings.cents = 37;
    });

    assert_matches_golden("m1_ac_14_tune", &output, 1e-5);
}

#[test]
fn m1_ac_14_attack_rises_linearly_from_silence_to_full_level() {
    // 10 ms: 480 frames at 48 kHz.
    let output = render_one_press(constant(0.5, 2000), 2000, |settings| {
        settings.attack = Duration::from_millis(10);
    });

    assert_level(&output, 0..1, 0.0, "the first frame");
    assert_level(&output, 120..121, 0.125, "a quarter of the attack");
    assert_level(&output, 240..241, 0.25, "half the attack");
    assert_level(&output, 480..2000, 0.5, "after the attack");
}

#[test]
fn m1_ac_14_release_during_the_attack_falls_from_the_level_reached() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 2000));
    pads[a1].settings.trigger_mode = TriggerMode::Gate;
    pads[a1].settings.attack = Duration::from_millis(10);
    pads[a1].settings.release = Duration::from_millis(10);
    let events = [press(a1, 0), release(a1, 240)];

    let output = render_offline(settings(2000), &pads, &events)
        .expect("rates match")
        .audio;

    // Half the attack is 0.25; half the release from there is 0.125.
    assert_level(&output, 240..241, 0.25, "the release starts");
    assert_level(&output, 480..481, 0.125, "half the release");
    assert_level(&output, 720..2000, 0.0, "after the release");
}

#[test]
fn m1_ac_14_attack_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.attack = Duration::from_millis(50);
    });

    assert_matches_golden("m1_ac_14_attack", &output, 1e-5);
}

#[test]
fn m1_ac_14_release_matches_golden() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(sine(440.0, 4800));
    pads[a1].settings.trigger_mode = TriggerMode::Gate;
    pads[a1].settings.release = Duration::from_millis(30);
    let events = [press(a1, 0), release(a1, 2400)];

    let output = render_offline(settings(4800), &pads, &events)
        .expect("rates match")
        .audio;

    assert_matches_golden("m1_ac_14_release", &output, 1e-5);
}

/// A Chop of `length` frames rising in steps of 1/`length`, from 1/`length` at the
/// first frame to 1 at the last, the same on both channels.
fn ramp(length: usize) -> StereoBuffer {
    let frames = (1..=length)
        .map(|n| [n as f32 / length as f32; 2])
        .collect();
    StereoBuffer::new(SAMPLE_RATE, frames)
}

#[test]
fn m1_ac_14_reverse_plays_the_chop_from_its_end_to_its_start() {
    let output = render_one_press(ramp(16), 32, |settings| settings.reverse = true);

    for frame in 0..16 {
        let expected = (16 - frame) as f32 / 16.0;
        assert_level(&output, frame..frame + 1, expected, "reversed ramp");
    }
    assert_level(&output, 16..32, 0.0, "after the Chop");
}

#[test]
fn m1_ac_14_reverse_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.reverse = true;
        settings.semitones = 3;
    });

    assert_matches_golden("m1_ac_14_reverse", &output, 1e-5);
}

/// 10 ms at 48 kHz: the loop crossfade.
const CROSSFADE_FRAMES: usize = 480;

#[test]
fn m1_ac_14_loop_crossfades_the_chop_end_into_its_start_with_equal_power() {
    // A 2000-frame ramp: every pass plays the whole Chop, and its last 480 frames cross
    // into the first 480 of the next pass, which so starts 480 frames before this one
    // ends: passes start 1520 frames apart.
    let output = render_one_press(ramp(2000), 6000, |settings| settings.looping = true);
    let ramp_at = |frame: usize| (frame + 1) as f32 / 2000.0;
    let half_power = std::f32::consts::FRAC_1_SQRT_2;

    assert_level(
        &output,
        0..1,
        ramp_at(0),
        "the first pass starts at the start",
    );
    assert_level(&output, 1519..1520, ramp_at(1519), "before the crossfade");
    assert_level(
        &output,
        1760..1761,
        (ramp_at(1760) + ramp_at(240)) * half_power,
        "halfway through the crossfade",
    );
    assert_level(&output, 2000..2001, ramp_at(480), "the second pass");
    // The second pass is 1520 frames long.
    assert_level(&output, 3520..3521, ramp_at(480), "the third pass");
}

/// The crossfade lasts 10 ms of output whatever the tune: at +12 semitones a 4000-frame
/// ramp plays a pass in 2000 frames, and its last 480 output frames (960 Chop frames)
/// cross into the first 960 frames of the Chop.
#[test]
fn m1_ac_20_the_loop_crossfade_lasts_10_ms_of_output_at_plus_12_semitones() {
    let output = render_one_press(ramp(4000), 4000, |settings| {
        settings.looping = true;
        settings.semitones = 12;
    });
    let ramp_at = |frame: usize| (frame + 1) as f32 / 4000.0;
    let half_power = std::f32::consts::FRAC_1_SQRT_2;

    assert_level(&output, 1519..1520, ramp_at(3038), "before the crossfade");
    assert_level(
        &output,
        1760..1761,
        (ramp_at(3520) + ramp_at(480)) * half_power,
        "halfway through the crossfade",
    );
    assert_level(&output, 2000..2001, ramp_at(960), "after the crossfade");
}

#[test]
fn m1_ac_14_loop_reversed_repeats_from_the_end_to_the_start() {
    let output = render_one_press(ramp(2000), 4000, |settings| {
        settings.looping = true;
        settings.reverse = true;
    });
    let reversed_at = |frame: usize| (2000 - frame) as f32 / 2000.0;

    assert_level(&output, 0..1, reversed_at(0), "the first pass");
    assert_level(&output, 2000..2001, reversed_at(480), "the second pass");
}

#[test]
fn m1_ac_14_loop_matches_golden() {
    let output = render_one_press(sine(440.0, 2000), 9600, |settings| {
        settings.looping = true;
    });

    assert_matches_golden("m1_ac_14_loop", &output, 1e-5);
}

#[test]
fn m1_ac_14_a_looping_gate_pad_loops_until_released_then_releases() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 1000));
    pads[a1].settings.looping = true;
    pads[a1].settings.trigger_mode = TriggerMode::Gate;
    pads[a1].settings.release = Duration::from_millis(10);
    let events = [press(a1, 0), release(a1, 5000)];

    let output = render_offline(settings(8000), &pads, &events)
        .expect("rates match")
        .audio;

    // Passes after the first are 520 frames, from frame 1000 on, and cross into the
    // next pass in their last 480: frame 4130 is early in the eighth pass.
    assert_level(&output, 4130..4131, 0.5, "held past seven passes");
    // The release lasts 480 frames.
    assert_level(&output, 5480..8000, 0.0, "after the release");
}

#[test]
fn m1_ac_14_a_looping_one_shot_pad_loops_past_its_release_until_stopped() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 1000));
    pads[a1].settings.looping = true;
    let events = [
        press(a1, 0),
        release(a1, 100),
        PadEvent::Stop {
            pad: a1,
            at: OutputFrame(10_000),
        },
    ];

    let output = render_offline(settings(12_000), &pads, &events)
        .expect("rates match")
        .audio;

    // Frame 9330 is early in the eighteenth pass, before its crossfade.
    assert_level(&output, 9330..9331, 0.5, "still looping, 17 passes in");
    assert_level(&output, 10_000 + FADE_FRAMES..12_000, 0.0, "after the stop");
}

#[test]
fn m1_ac_20_the_loop_joint_is_no_steeper_than_the_crossfade_allows() {
    // 480 Hz is 100 frames per period; 4825 frames end a quarter period in, at the
    // sine's peak, so a joint without a crossfade would jump by 0.5.
    let (amplitude, frequency, length) = (0.5_f64, 480.0_f64, 4825);
    let output = render_one_press(sine(frequency, length), 5 * length, |settings| {
        settings.looping = true;
    });

    // The crossfade sums the sine at two phases, a·cos + b·sin over 480 frames. Its
    // step per frame is at most √2 times the sine's steepest step plus √2 times
    // the amplitude times the steepest step of the crossfade gains, π/2 per 480 frames.
    let sine_step = std::f64::consts::TAU * frequency / 48_000.0 * amplitude;
    let gain_step = std::f64::consts::FRAC_PI_2 / CROSSFADE_FRAMES as f64 * amplitude;
    let allowed = (std::f64::consts::SQRT_2 * (sine_step + gain_step)) as f32;
    let frames = output.frames();
    for frame in 1..frames.len() {
        let step = (frames[frame][0] - frames[frame - 1][0]).abs();
        assert!(
            step <= allowed,
            "frame {frame} steps by {step}, more than {allowed}"
        );
    }
    assert!(
        frames[5 * length - 1][0] != 0.0,
        "the loop stopped before the end of the render"
    );
}

/// The amplitude of the steady sine in the left channel of `output`'s last 9600
/// frames, from their RMS. 9600 frames hold whole periods of every sine these tests
/// use: 250, 1000 and 4000 Hz at 48 kHz.
fn steady_amplitude(output: &StereoBuffer) -> f64 {
    let frames = output.frames();
    let tail = &frames[frames.len() - 9600..];
    let power = tail
        .iter()
        .map(|frame| f64::from(frame[0]).powi(2))
        .sum::<f64>()
        / tail.len() as f64;
    (2.0 * power).sqrt()
}

/// Renders a 0.5-amplitude sine at `frequency` Hz through the filter for 0.5 s and
/// returns the gain of its steady part.
fn filter_gain(frequency: f64, filter: Filter) -> f64 {
    let output = render_one_press(sine(frequency, 24_000), 24_000, |settings| {
        settings.filter = filter;
    });
    steady_amplitude(&output) / 0.5
}

/// The gain at `frequency` of the 2-pole analogue filter with quality `q` and cutoff
/// `cutoff`, moved to 48 kHz by the bilinear transform with the cutoff prewarped:
/// textbook formulas, `low_pass` 1 / |1 − w² + jw/q| and high-pass w² times that,
/// with w = tan(π·frequency/48 000) / tan(π·cutoff/48 000).
fn bilinear_gain(low_pass: bool, frequency: f64, cutoff: f64, q: f64) -> f64 {
    let warp = |hz: f64| (std::f64::consts::PI * hz / 48_000.0).tan();
    let w = warp(frequency) / warp(cutoff);
    let low = 1.0 / ((1.0 - w * w).powi(2) + (w / q).powi(2)).sqrt();
    if low_pass { low } else { w * w * low }
}

fn filter(filter_type: FilterType, cutoff: f32, resonance: f32) -> Filter {
    Filter {
        filter_type,
        cutoff,
        resonance,
    }
}

/// Fails unless `actual` is within 1 % of `expected`.
fn assert_gain(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual / expected - 1.0).abs() <= 0.01,
        "{what}: gain {actual}, expected {expected}"
    );
}

#[test]
fn m1_ac_14_low_pass_passes_low_frequencies_and_cuts_high_ones_at_12_db_per_octave() {
    let low_pass = filter(FilterType::LowPass, 1000.0, 0.0);
    let butterworth = std::f64::consts::FRAC_1_SQRT_2;

    for frequency in [250.0, 1000.0, 4000.0] {
        assert_gain(
            filter_gain(frequency, low_pass),
            bilinear_gain(true, frequency, 1000.0, butterworth),
            &format!("{frequency} Hz"),
        );
    }
}

#[test]
fn m1_ac_14_low_pass_at_full_resonance_peaks_at_q_10_at_the_cutoff() {
    let gain = filter_gain(1000.0, filter(FilterType::LowPass, 1000.0, 100.0));

    assert_gain(gain, 10.0, "at the cutoff");
}

#[test]
fn m1_ac_14_high_pass_passes_high_frequencies_and_cuts_low_ones_at_12_db_per_octave() {
    let high_pass = filter(FilterType::HighPass, 1000.0, 0.0);
    let butterworth = std::f64::consts::FRAC_1_SQRT_2;

    for frequency in [250.0, 1000.0, 4000.0] {
        assert_gain(
            filter_gain(frequency, high_pass),
            bilinear_gain(false, frequency, 1000.0, butterworth),
            &format!("{frequency} Hz"),
        );
    }
}

#[test]
fn m1_ac_14_high_pass_at_half_resonance_has_the_q_halfway_from_0_707_to_10() {
    // 0.707 + (10 − 0.707) / 2 = 5.354.
    let gain = filter_gain(1000.0, filter(FilterType::HighPass, 1000.0, 50.0));

    assert_gain(gain, 5.354, "at the cutoff");
}

#[test]
fn m1_ac_14_low_pass_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.filter = filter(FilterType::LowPass, 300.0, 40.0);
    });

    assert_matches_golden("m1_ac_14_low_pass", &output, 1e-5);
}

#[test]
fn m1_ac_14_high_pass_matches_golden() {
    let output = render_one_press(sine(440.0, 4800), 4800, |settings| {
        settings.filter = filter(FilterType::HighPass, 2000.0, 40.0);
    });

    assert_matches_golden("m1_ac_14_high_pass", &output, 1e-5);
}

/// Proves the allocation guard that wraps engine processing in tests: an allocation
/// inside it must fail the run. The guard aborts the whole test binary, so the
/// allocation happens in a child process.
#[test]
fn m0_ac_09_allocation_inside_processing_fails_the_test() {
    if in_child_process() {
        assert_no_alloc::assert_no_alloc(|| drop(std::hint::black_box(vec![0_u8; 64])));
        return;
    }

    let child = run_in_child_process("m0_ac_09_allocation_inside_processing_fails_the_test");

    let stderr = String::from_utf8_lossy(&child.stderr);
    assert!(
        !child.status.success(),
        "the child that allocated inside processing passed; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("memory allocation of 64 bytes"),
        "the child failed for another reason than the guard; stderr:\n{stderr}"
    );
}
