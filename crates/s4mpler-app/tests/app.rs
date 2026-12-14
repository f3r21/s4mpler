//! Seam 4 of ADR-0010: the app on a simulated audio device.

mod support;

use std::collections::BTreeSet;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::SourceAudio;
use s4mpler_engine::{SampleRate, StereoBuffer, test_sound};
use s4mpler_project::{
    Bank, Channels, ChokeGroup, Chop, ContentHash, Edit, OpenProject, PadId, PadSettings, Project,
    Source, SourceFrames, SourceId, TriggerMode, VoiceMode, Volume,
};
use support::{
    BUFFER_FRAMES, PLAYED_GAIN, SimulatedDevice, at_full_velocity, start_app, start_app_on,
    start_app_rendered, start_app_with_project, start_app_with_project_rendered,
    start_app_with_test_sound, start_app_with_test_sound_on, wav::read_golden,
};

/// Frames of each generated Chop: two buffers of the simulated device.
const CHOP_FRAMES: usize = 2 * BUFFER_FRAMES;

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("test Pads are 1 to 16")
}

/// The level of the `index`th Chop of [`chopped_project`] on the left channel; the right
/// channel holds its negative.
fn chop_level(index: usize) -> f32 {
    0.01 * (index + 1) as f32
}

/// A Project with one generated stereo Source at 48 kHz, holding one Chop of
/// [`CHOP_FRAMES`] on each of `pads` in order. The `index`th Chop is a constant
/// [`chop_level`], so the first frame a Pad plays tells which Chop it is.
fn chopped_project(pads: &[PadId]) -> (Project, SourceAudio) {
    let frames: Vec<[f32; 2]> = (0..pads.len())
        .flat_map(|index| [[chop_level(index), -chop_level(index)]; CHOP_FRAMES])
        .collect();
    project_of(pads, frames, |_, _| PadSettings::default())
}

/// A Project with one stereo Source at 48 kHz holding `frames`, cut into equal Chops,
/// one on each of `pads` in order, with the Pad Settings `settings` gives each.
fn project_of(
    pads: &[PadId],
    frames: Vec<[f32; 2]>,
    settings: impl Fn(usize, PadId) -> PadSettings,
) -> (Project, SourceAudio) {
    let id = SourceId(0);
    let chop_frames = (frames.len() / pads.len()) as u64;
    let mut project = OpenProject::new(Project::new());
    project
        .apply(Edit::AddSource(Source {
            id,
            file_name: "generated.wav".to_owned(),
            content_hash: ContentHash("generated".to_owned()),
            sample_rate: 48_000,
            channels: Channels::Stereo,
            length: SourceFrames(frames.len() as u64),
        }))
        .expect("the Source is new");
    for (index, &pad) in pads.iter().enumerate() {
        let start = index as u64 * chop_frames;
        let chop = Chop {
            source: id,
            start: SourceFrames(start),
            end: SourceFrames(start + chop_frames),
        };
        project
            .apply(Edit::CreateChop {
                chop,
                selected: pad,
                bank: pad.bank(),
            })
            .expect("the Pad is empty");
        project
            .apply(Edit::SetPadSettings {
                pad,
                settings: settings(index, pad),
            })
            .expect("the Pad exists");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(48_000), frames);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

/// Asserts that `buffer` starts with the `index`th Chop of [`chopped_project`], played by
/// a key or a click.
fn assert_plays_chop(buffer: &[[f32; 2]], index: usize, what: &str) {
    let level = chop_level(index) * PLAYED_GAIN;
    assert!(
        (buffer[0][0] - level).abs() <= 1e-6 && (buffer[0][1] + level).abs() <= 1e-6,
        "{what}: played {:?}, Chop {index} is [{level}, -{level}]",
        buffer[0]
    );
}

fn assert_silent(buffer: &[[f32; 2]], what: &str) {
    assert!(
        buffer.iter().flatten().all(|&sample| sample == 0.0),
        "{what}: the buffer is silent"
    );
}

#[test]
fn m0_ac_04_window_shows_the_app_name_and_pad_a1() {
    let device = SimulatedDevice::new();
    let harness = start_app(&device);

    harness.get_by_label("S4MPLER");
    harness.get_by_label("Pad A1, key 1");
}

/// No sound is loaded behind the Project's back: Pad A1 of a new Project holds no
/// Chop, shows empty and plays nothing.
#[test]
fn m1_ac_11_pad_a1_of_a_new_project_is_empty_and_silent() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    harness.get_by_label("Pad A1, key 1");

    harness.key_press(Key::Num1);
    harness.run();

    assert_silent(&device.render_buffer(), "key 1 on the empty Pad A1");
    assert_silent(&device.render_buffer(), "the buffer after");
}

#[test]
fn m0_ac_07_key_1_starts_the_test_sound_in_the_next_buffer() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    let silence = device.render_buffer();
    assert!(
        silence.iter().flatten().all(|&sample| sample == 0.0),
        "the app plays nothing before a key is pressed"
    );

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    let played = at_full_velocity(&device.render_buffer());

    let test_sound = test_sound();
    let expected = &test_sound.frames()[..BUFFER_FRAMES];
    for (frame, (played, expected)) in played.iter().zip(expected).enumerate() {
        for channel in 0..2 {
            let difference = (played[channel] - expected[channel]).abs();
            assert!(
                difference <= 1e-6,
                "frame {frame}, channel {channel}: played {}, test sound {}",
                played[channel],
                expected[channel]
            );
        }
    }
}

/// The end-to-end scenario of the M0 verification ticket (#8), written from spec #1 alone:
/// the app on the simulated device, key `1`, and the whole captured sound compared with
/// the reviewed golden of the offline render seam (M0-AC-06), so the expectation does not
/// come from the code under test.
#[test]
fn m0_ac_07_scenario_key_1_plays_the_golden_test_sound() {
    const GOLDEN: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../s4mpler-engine/tests/golden/m0_ac_06_pad_event_at_frame_0.wav"
    );
    let golden = read_golden(GOLDEN.as_ref());
    assert_eq!(
        golden.sample_rate(),
        SampleRate::from_hz(48_000),
        "the golden is at 48 kHz"
    );
    let golden: Vec<f32> = golden.frames().iter().flatten().copied().collect();
    let buffers = golden.len() / 2 / BUFFER_FRAMES;

    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    harness.get_by_label("Pad A1, key 1, Chop 250 ms");
    for _ in 0..3 {
        let before = device.render_buffer();
        assert!(
            before.iter().flatten().all(|&sample| sample == 0.0),
            "the app plays nothing before a key is pressed"
        );
    }

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    let captured: Vec<f32> = (0..buffers)
        .flat_map(|_| at_full_velocity(&device.render_buffer()))
        .flatten()
        .collect();

    assert_eq!(captured.len(), golden.len(), "captured sample count");
    for (index, (captured, golden)) in captured.iter().zip(&golden).enumerate() {
        assert!(
            (captured - golden).abs() <= 1e-6,
            "frame {}, channel {}: captured {captured}, golden {golden}",
            index / 2,
            index % 2
        );
    }
    assert!(
        captured[..2 * BUFFER_FRAMES].iter().any(|&s| s != 0.0),
        "the first buffer after the key event is not silent"
    );
}

/// #17: a device without 48 kHz or 128-frame buffers still opens and plays the test
/// sound, at the device's rate, at its original pitch and length.
#[test]
fn m0_ac_05_key_1_plays_the_test_sound_on_a_44_1_khz_device_with_512_frame_buffers() {
    let device = SimulatedDevice::offering(44_100, 512..=4096);
    let mut harness = start_app_with_test_sound(&device);
    let silence = device.render_buffer();
    assert_eq!(silence.len(), 512, "the app plays in the device's buffers");
    assert!(
        silence.iter().flatten().all(|&sample| sample == 0.0),
        "the app plays nothing before a key is pressed"
    );

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    // 300 ms at 44.1 kHz: longer than the 250 ms test sound.
    let played: Vec<[f32; 2]> = (0..26)
        .flat_map(|_| at_full_velocity(&device.render_buffer()))
        .collect();

    assert!(
        played[..512].iter().flatten().any(|&sample| sample != 0.0),
        "the test sound starts in the first buffer after the key"
    );
    // From 100 ms on the test sound is its decaying 440 Hz sine alone (spec #1: a
    // decaying sine burst with a noise click): played at 44.1 kHz, it keeps its pitch
    // and timing. Computed from the formula, not from the converted copy.
    for (n, frame) in played.iter().enumerate().take(4_851).skip(4_410) {
        let seconds = n as f64 / 44_100.0;
        let sine = 0.5 * (-seconds / 0.05).exp() * (std::f64::consts::TAU * 440.0 * seconds).sin();
        for (channel, &sample) in frame.iter().enumerate() {
            assert!(
                (f64::from(sample) - sine).abs() <= 1e-4,
                "frame {n}, channel {channel}: played {frame:?}, the sine is {sine}"
            );
        }
    }
    let sounding = played
        .iter()
        .rposition(|frame| frame.iter().any(|&sample| sample != 0.0))
        .map_or(0, |last| last + 1);
    assert_eq!(sounding, 11_025, "the test sound lasts 250 ms at 44.1 kHz");
}

/// #17: a mono device that takes only 16-bit integers still opens and plays the test
/// sound in the first buffer after the key.
#[test]
fn m0_ac_05_key_1_plays_the_test_sound_on_a_mono_16_bit_integer_device() {
    let device = SimulatedDevice::offering_format(1, cpal::SampleFormat::I16);
    let mut harness = start_app_with_test_sound(&device);
    let silence = device.render_samples::<i16>();
    assert_eq!(silence.len(), BUFFER_FRAMES, "one sample per frame");
    assert!(
        silence.iter().all(|&sample| sample == 0),
        "the app plays nothing before a key is pressed"
    );

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    let played = device.render_samples::<i16>();

    // The test sound is the same on both channels, so mono is that channel, in steps
    // of 1 / 32768.
    let test_sound = test_sound();
    for (frame, (&played, expected)) in played.iter().zip(test_sound.frames()).enumerate() {
        let played = f32::from(played) / 32_768.0;
        let expected = expected[0] * PLAYED_GAIN;
        assert!(
            (played - expected).abs() <= 1.0 / 32_768.0,
            "frame {frame}: played {played}, test sound at velocity 100 {expected}"
        );
    }
    assert!(
        played.iter().any(|&sample| sample != 0),
        "the first buffer after the key is not silent"
    );
}

/// The stop-Pad event travels the engine queue like a press: Shift with key `1` fades
/// the test sound out within 2 ms (96 frames, inside the next 128-frame buffer).
#[test]
fn m1_ac_30_shift_and_key_1_stops_the_test_sound() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    let playing = device.render_buffer();
    assert!(
        playing.iter().flatten().any(|&sample| sample != 0.0),
        "key 1 plays the test sound"
    );

    harness.key_press_modifiers(eframe::egui::Modifiers::SHIFT, eframe::egui::Key::Num1);
    harness.run();
    let fading = device.render_buffer();
    let after = device.render_buffer();

    assert!(
        fading[96..].iter().flatten().all(|&sample| sample == 0.0),
        "the test sound is silent 2 ms after Shift+1"
    );
    assert!(
        after.iter().flatten().all(|&sample| sample == 0.0),
        "the test sound stays stopped"
    );
}

/// The spec's converted copy at the engine rate (rubato) feeds a Chop's playback: a
/// 10 kHz sine Source at 44.1 kHz, chopped from 0.1 s, plays on the 48 kHz device as
/// that sine sampled at 48 kHz. Linear interpolation would be off by up to 0.03 here.
/// No acceptance criterion names the conversion; this checks the Implementation
/// Decision of spec #22.
#[test]
fn a_chop_of_a_44_1_khz_source_plays_at_48_khz_as_the_band_limited_conversion() {
    const SOURCE_RATE: u32 = 44_100;
    const TONE_HZ: f64 = 10_000.0;
    let tone = |seconds: f64| 0.5 * (std::f64::consts::TAU * TONE_HZ * seconds).sin();
    let frames: Vec<[f32; 2]> = (0..SOURCE_RATE)
        .map(|n| {
            let sample = tone(f64::from(n) / f64::from(SOURCE_RATE)) as f32;
            [sample, sample]
        })
        .collect();
    let id = SourceId(0);
    let mut project = OpenProject::new(Project::new());
    project
        .apply(Edit::AddSource(Source {
            id,
            file_name: "tone.wav".to_owned(),
            content_hash: ContentHash("tone".to_owned()),
            sample_rate: SOURCE_RATE,
            channels: Channels::Stereo,
            length: SourceFrames(u64::from(SOURCE_RATE)),
        }))
        .expect("the Source is new");
    let a1 = pad(Bank::A, 1);
    project
        .apply(Edit::CreateChop {
            chop: Chop {
                source: id,
                start: SourceFrames(4_410),
                end: SourceFrames(26_460),
            },
            selected: a1,
            bank: Bank::A,
        })
        .expect("A1 is empty");
    let audio = StereoBuffer::new(SampleRate::from_hz(SOURCE_RATE), frames);
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_project(
        &device,
        project.project().clone(),
        SourceAudio::from([(id, audio)]),
    );

    harness.key_press(Key::Num1);
    harness.run();
    let played: Vec<[f32; 2]> = (0..10)
        .flat_map(|_| at_full_velocity(&device.render_buffer()))
        .collect();

    // The Chop starts at 0.1 s of the Source.
    for (n, frame) in played.iter().enumerate() {
        let expected = tone(0.1 + n as f64 / 48_000.0) as f32;
        for sample in frame {
            assert!(
                (sample - expected).abs() <= 1e-3,
                "frame {n}: played {sample}, the sine is {expected}"
            );
        }
    }
}

#[test]
fn m0_ac_08_window_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_rendered(&device);

    harness.snapshot("m0_ac_08_main_window");
}

/// The opaque pixels of the window's last frame that have a colour of the Instrument Kit,
/// as `(x, y, rgb)`, at most five. The colours are read from the Kit file's text.
fn instrument_pixels(
    harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>,
) -> Vec<(u32, u32, [u8; 3])> {
    const INSTRUMENT: &str = include_str!("../../../design/kits/instrument/kit.json");
    let instrument: BTreeSet<[u8; 3]> = INSTRUMENT
        .match_indices('#')
        .filter_map(|(at, _)| {
            let hex = INSTRUMENT.get(at + 1..at + 7)?;
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
            Some([channel(0)?, channel(2)?, channel(4)?])
        })
        .collect();
    let image = harness.render().expect("the window renders");
    image
        .enumerate_pixels()
        .filter_map(|(x, y, pixel)| {
            let [r, g, b, a] = pixel.0;
            (a == u8::MAX && instrument.contains(&[r, g, b])).then_some((x, y, [r, g, b]))
        })
        .take(5)
        .collect()
}

/// #26: the main window paints only through `s4mpler-ui` and the active Kit. With the
/// test Kit `kit-swap` made active at runtime, the next frame holds no colour of the
/// Instrument Kit, so no colour comes from anywhere else.
#[test]
fn m1_ac_33_main_window_uses_a_new_kit_from_the_next_frame() {
    const KIT_SWAP: &str = include_str!("../../s4mpler-gallery/tests/kits/kit-swap/kit.json");
    let device = SimulatedDevice::new();
    let mut harness = start_app_rendered(&device);
    assert!(
        !instrument_pixels(&mut harness).is_empty(),
        "the window starts with the Instrument Kit"
    );

    let kit_swap = s4mpler_ui::Kit::from_json(KIT_SWAP).expect("kit-swap is a valid Kit");
    s4mpler_ui::set_kit(&harness.ctx, kit_swap);
    harness.step();

    let found = instrument_pixels(&mut harness);
    assert!(
        found.is_empty(),
        "Instrument colours in the first frame after the swap, as (x, y, rgb): {found:?}"
    );
}

#[test]
fn m1_ac_11_a_pad_key_plays_its_pad_of_the_current_bank() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::A, 5)]);
    let mut harness = start_app_with_project(&device, project, sources);
    assert_silent(&device.render_buffer(), "before a key");

    harness.key_press(Key::Q);
    harness.run();

    assert_plays_chop(&device.render_buffer(), 0, "key Q plays Pad A5");
}

#[test]
fn m1_ac_11_the_key_of_an_empty_pad_plays_nothing() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::A, 5)]);
    let mut harness = start_app_with_project(&device, project, sources);

    harness.key_press(Key::Num1);
    harness.run();

    assert_silent(&device.render_buffer(), "key 1 on the empty Pad A1");
}

/// Pad keys are matched by physical position: on a German keyboard the key at the US
/// `Z` position is labelled `Y`, and it plays Pad 13.
#[test]
fn m1_ac_11_pad_keys_are_matched_by_physical_position() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::A, 13)]);
    let mut harness = start_app_with_project(&device, project, sources);

    for pressed in [true, false] {
        harness.event(Event::Key {
            key: Key::Y,
            physical_key: Some(Key::Z),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
    harness.run();

    assert_plays_chop(&device.render_buffer(), 0, "the key at Z plays Pad A13");
}

#[test]
fn m1_ac_12_arrows_switch_banks_without_wrapping_and_keys_play_the_shown_bank() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::A, 1), pad(Bank::B, 1), pad(Bank::D, 1)]);
    let mut harness = start_app_with_project(&device, project, sources);
    let press_1 = |harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>| {
        harness.key_press(Key::Num1);
        harness.run();
        let played = device.render_buffer();
        // Let the two-buffer Chop end before the next press.
        device.render_buffer();
        played
    };

    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.get_by_label("Pad A1, key 1, Chop 5 ms");
    assert_plays_chop(&press_1(&mut harness), 0, "← on Bank A stays on A");

    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.get_by_label("Pad B1, key 1, Chop 5 ms");
    assert_plays_chop(&press_1(&mut harness), 1, "→ shows Bank B");

    for _ in 0..3 {
        harness.key_press(Key::ArrowRight);
    }
    harness.run();
    harness.get_by_label("Pad D1, key 1, Chop 5 ms");
    assert_plays_chop(&press_1(&mut harness), 2, "→ past D stays on D");

    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.get_by_label("Pad C1, key 1");
    assert_silent(
        &press_1(&mut harness),
        "← shows Bank C, whose Pad 1 is empty",
    );
}

/// Fails unless both channels of the first frame of `buffer` are 4.1521 dB, which is
/// 40 · log10(127 / 100), below `full`, within 0.01 dB.
fn assert_plays_at_velocity_100(buffer: &[[f32; 2]], full: f32, what: &str) {
    for sample in buffer[0] {
        let decibels = 20.0 * (sample.abs() / full).log10();
        assert!(
            (decibels + 4.1521).abs() <= 0.01,
            "{what}: {decibels} dB from the Pad's gain, expected -4.1521 dB"
        );
    }
}

#[test]
fn issue_79_a_key_and_a_click_play_a_pad_at_velocity_100() {
    let device = SimulatedDevice::new();
    // −20 dB is a gain of 0.1.
    let (project, sources) = project_of(
        &[pad(Bank::A, 3)],
        vec![[0.5, -0.5]; CHOP_FRAMES],
        |_, _| PadSettings {
            volume: Volume::new(-20.0).expect("-20 dB is a volume"),
            ..PadSettings::default()
        },
    );
    let mut harness = start_app_with_project(&device, project, sources);

    harness.key_press(Key::Num3);
    harness.run();
    assert_plays_at_velocity_100(&device.render_buffer(), 0.05, "key 3");
    // Let the two-buffer Chop end before the click.
    device.render_buffer();

    harness.get_by_label("Pad A3, key 3, Chop 5 ms").click();
    harness.run();
    assert_plays_at_velocity_100(&device.render_buffer(), 0.05, "a click on Pad A3");
}

#[test]
fn m1_ac_13_clicking_a_pad_selects_it_and_plays_it() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::A, 3)]);
    let mut harness = start_app_with_project(&device, project, sources);
    let selected = |harness: &egui_kittest::Harness<'_, s4mpler_app::App>, label| {
        harness.get_by_label(label).accesskit_node().toggled() == Some(Toggled::True)
    };
    assert!(
        selected(&harness, "Pad A1, key 1"),
        "Pad A1 starts selected"
    );
    assert!(
        !selected(&harness, "Pad A3, key 3, Chop 5 ms"),
        "Pad A3 starts unselected"
    );

    harness.get_by_label("Pad A3, key 3, Chop 5 ms").click();
    harness.run();

    assert_plays_chop(&device.render_buffer(), 0, "the click plays Pad A3");
    assert!(
        selected(&harness, "Pad A3, key 3, Chop 5 ms"),
        "the click selects Pad A3"
    );
    assert!(!selected(&harness, "Pad A1, key 1"), "one Pad is selected");
}

/// Shift with a Pad key stops that Pad of the shown Bank: the Chop on Pad B6 would play
/// for another 128 frames, but is silent 2 ms (96 frames) after Shift+W.
#[test]
fn m1_ac_30_shift_and_a_pad_key_stops_that_pad_of_the_current_bank() {
    let device = SimulatedDevice::new();
    let (project, sources) = chopped_project(&[pad(Bank::B, 6)]);
    let mut harness = start_app_with_project(&device, project, sources);
    harness.key_press(Key::ArrowRight);
    harness.key_press(Key::W);
    harness.run();
    assert_plays_chop(&device.render_buffer(), 0, "W plays Pad B6");

    harness.key_press_modifiers(Modifiers::SHIFT, Key::W);
    harness.run();
    let fading = device.render_buffer();

    assert_silent(&fading[96..], "2 ms after Shift+W");
}

/// The Pad area of the Play View with a Project like the approved mockup's
/// (`design/screens/m1/play-view.png`): nine Chops with their modes, Pad A1 selected.
#[test]
fn m1_play_view_pad_area_matches_the_approved_snapshot() {
    let pads: Vec<PadId> = (1..=9).map(|number| pad(Bank::A, number)).collect();
    // Each Chop is a decaying tone of its own pitch, half a second long.
    let chop_frames = 24_000;
    let frames = (0..pads.len() * chop_frames)
        .map(|frame| {
            let (index, at) = (frame / chop_frames, (frame % chop_frames) as f32);
            let level = 0.8 * (1.0 - at / chop_frames as f32).powi(2);
            let sample = level * (at * 0.002 * (index + 1) as f32).sin();
            [sample, sample * 0.9]
        })
        .collect();
    let choke_1 = ChokeGroup::new(1).expect("1 is a Choke Group");
    let (project, sources) = project_of(&pads, frames, |index, _| {
        let mut settings = PadSettings::default();
        match index {
            1 => {
                settings.trigger_mode = TriggerMode::Gate;
                settings.looping = true;
            }
            6 => settings.choke_group = choke_1,
            7 => {
                settings.reverse = true;
                settings.choke_group = choke_1;
            }
            8 => settings.voice_mode = VoiceMode::Poly,
            _ => {}
        }
        settings
    });
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_project_rendered(&device, project, sources);

    harness.snapshot("m1_play_view_pad_area");
}

/// Opens the Settings window with ⌘, as the user would.
fn open_settings(harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
}

/// Clicks the option labelled `label` of a Segmented in the Settings window.
fn choose(harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>, label: &str) {
    harness
        .get_by_role_and_label(Role::RadioButton, label)
        .click();
    harness.run();
}

/// Whether the Segmented option labelled `label` is on.
fn is_on(harness: &egui_kittest::Harness<'_, s4mpler_app::App>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::RadioButton, label)
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

/// Presses key 1 and returns for how many frames, over `buffers` buffers of `device`,
/// the test sound sounds.
fn sounding_frames(
    harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>,
    device: &SimulatedDevice,
    buffers: usize,
) -> usize {
    harness.key_press(Key::Num1);
    harness.run();
    let played: Vec<[f32; 2]> = (0..buffers).flat_map(|_| device.render_buffer()).collect();
    played
        .iter()
        .rposition(|frame| frame.iter().any(|&sample| sample != 0.0))
        .map_or(0, |last| last + 1)
}

#[test]
fn m1_ac_29_command_comma_opens_settings_with_what_audio_plays_at() {
    let device = SimulatedDevice::named("Speakers", 44_100..=48_000, 64..=512);
    let mut harness = start_app_on(device.host(), None);
    assert!(
        harness
            .query_by_role_and_label(Role::ComboBox, "Output device")
            .is_none(),
        "Settings is closed at start"
    );

    open_settings(&mut harness);

    let output = harness.get_by_role_and_label(Role::ComboBox, "Output device");
    assert_eq!(output.accesskit_node().value().as_deref(), Some("Speakers"));
    assert!(is_on(&harness, "48 kHz"), "48 kHz is the default rate");
    assert!(!is_on(&harness, "44.1 kHz"));
    assert!(
        is_on(&harness, "128"),
        "128 frames is the default buffer size"
    );
    for label in ["64", "256", "512"] {
        assert!(!is_on(&harness, label), "{label} is off");
    }
}

#[test]
fn m1_ac_29_changing_the_buffer_size_restarts_audio_with_it_and_keeps_the_pads() {
    let device = SimulatedDevice::named("Speakers", 48_000..=48_000, 64..=512);
    let mut harness = start_app_with_test_sound_on(device.host(), None);
    assert_eq!(device.render_buffer().len(), 128, "the default buffer size");

    open_settings(&mut harness);
    choose(&mut harness, "256");

    assert_eq!(device.streams_built(), 2, "audio restarted once");
    assert!(is_on(&harness, "256"), "Settings shows the new size");
    let silence = device.render_buffer();
    assert_eq!(silence.len(), 256, "audio plays in buffers of 256 frames");
    assert!(silence.iter().flatten().all(|&sample| sample == 0.0));
    harness.key_press(Key::Num1);
    harness.run();
    let played = at_full_velocity(&device.render_buffer());
    let test_sound = test_sound();
    for (frame, (played, expected)) in played.iter().zip(test_sound.frames()).enumerate() {
        assert!(
            (played[0] - expected[0]).abs() <= 1e-6 && (played[1] - expected[1]).abs() <= 1e-6,
            "frame {frame}: played {played:?}, test sound {expected:?}"
        );
    }
}

#[test]
fn m1_ac_29_changing_the_output_device_moves_audio_there_and_keeps_the_pads() {
    let speakers = SimulatedDevice::named("Speakers", 48_000..=48_000, 128..=128);
    let headphones = SimulatedDevice::named("Headphones", 44_100..=44_100, 128..=512);
    let mut harness = start_app_with_test_sound_on(
        SimulatedDevice::host_of(&[speakers.clone(), headphones.clone()]),
        None,
    );
    assert!(speakers.is_playing(), "audio starts on the default device");
    assert!(!headphones.is_playing());

    open_settings(&mut harness);
    harness
        .get_by_role_and_label(Role::ComboBox, "Output device")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Headphones")
        .click();
    harness.run();

    assert!(!speakers.is_playing(), "the old device stops");
    assert!(headphones.is_playing(), "audio plays on the new device");
    let output = harness.get_by_role_and_label(Role::ComboBox, "Output device");
    assert_eq!(
        output.accesskit_node().value().as_deref(),
        Some("Headphones")
    );
    // The 250 ms test sound, converted to the new device's 44.1 kHz.
    assert_eq!(sounding_frames(&mut harness, &headphones, 100), 11_025);
}

#[test]
fn m1_ac_29_changing_the_sample_rate_reconverts_the_pads() {
    let device = SimulatedDevice::named("Speakers", 44_100..=48_000, 128..=128);
    let mut harness = start_app_with_test_sound_on(device.host(), None);

    open_settings(&mut harness);
    choose(&mut harness, "44.1 kHz");

    assert!(is_on(&harness, "44.1 kHz"));
    // The 250 ms test sound still lasts 250 ms at the new rate.
    assert_eq!(sounding_frames(&mut harness, &device, 100), 11_025);
}

#[test]
fn m1_ac_29_settings_offers_only_what_the_device_supports() {
    let device = SimulatedDevice::named("Speakers", 48_000..=48_000, 256..=4096);
    let mut harness = start_app_on(device.host(), None);

    open_settings(&mut harness);

    for label in ["64", "128"] {
        let node = harness.get_by_role_and_label(Role::RadioButton, label);
        assert!(node.accesskit_node().is_disabled(), "{label} is disabled");
    }
    for label in ["256", "512"] {
        let node = harness.get_by_role_and_label(Role::RadioButton, label);
        assert!(!node.accesskit_node().is_disabled(), "{label} is enabled");
    }
    assert!(is_on(&harness, "256"), "the nearest size the device allows");
    assert!(
        harness
            .query_by_role_and_label(Role::RadioButton, "48 kHz")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::RadioButton, "44.1 kHz")
            .is_none(),
        "a rate the device lacks is not offered"
    );
}

/// The status line names the output audio really plays at: on a device without the
/// default 48 kHz and 128 frames, the rate and buffer size the device gave (#17).
#[test]
fn m1_ac_29_the_status_line_shows_the_output_audio_plays_at() {
    let device = SimulatedDevice::named("Speakers", 44_100..=44_100, 512..=1024);
    let harness = start_app_on(device.host(), None);

    harness.get_by_label("Speakers · 44.1 kHz · 512");
}

/// The shortcut bar names the keys of the view it is in, as they work there.
#[test]
fn the_shortcut_bar_lists_the_keys_of_the_shown_view() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    for key in [
        "Space PLAY/STOP",
        "Return OVERDUB",
        "M METRONOME",
        "1–V PLAY",
        "⇧ + key STOP PAD",
        "← → BANK",
        "⌘Z UNDO",
        "⌘1 ⌘2 VIEW",
    ] {
        harness.get_by_label(key);
    }
    assert!(
        harness.query_by_label("T TAP").is_none(),
        "no Tap in the Play View"
    );

    support::show_chop_view(&mut harness);

    for key in [
        "Space PLAY",
        "T TAP",
        "Return MAKE CHOP",
        "1–V PADS",
        "⇧ + key STOP PAD",
        "← → BANK",
        "⌘Z UNDO",
        "⌘1 ⌘2 VIEW",
    ] {
        harness.get_by_label(key);
    }
}

#[test]
fn m1_ac_29_settings_are_stored_and_used_at_the_next_start() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("s4mpler").join("settings.json");
    let device = SimulatedDevice::named("Speakers", 44_100..=48_000, 64..=512);
    let mut harness = start_app_with_test_sound_on(device.host(), Some(path.clone()));
    open_settings(&mut harness);
    choose(&mut harness, "512");
    choose(&mut harness, "44.1 kHz");
    drop(harness);
    assert!(path.exists(), "the settings are stored");

    let device = SimulatedDevice::named("Speakers", 44_100..=48_000, 64..=512);
    let mut harness = start_app_with_test_sound_on(device.host(), Some(path));

    assert_eq!(device.streams_built(), 1, "audio opens once, as stored");
    assert_eq!(device.render_buffer().len(), 512, "the stored buffer size");
    // The 250 ms test sound at the stored 44.1 kHz.
    assert_eq!(sounding_frames(&mut harness, &device, 30), 11_025);
}

#[test]
fn m1_ac_29_settings_window_matches_the_approved_snapshot() {
    let device = SimulatedDevice::named("Speakers", 44_100..=48_000, 64..=512);
    let mut harness = start_app_rendered(&device);
    open_settings(&mut harness);

    harness.snapshot("m1_ac_29_settings_window");
}

/// The Settings window, like the main window, paints only through the active Kit.
#[test]
fn m1_ac_33_settings_window_uses_a_new_kit_from_the_next_frame() {
    const KIT_SWAP: &str = include_str!("../../s4mpler-gallery/tests/kits/kit-swap/kit.json");
    let device = SimulatedDevice::new();
    let mut harness = start_app_rendered(&device);
    open_settings(&mut harness);

    let kit_swap = s4mpler_ui::Kit::from_json(KIT_SWAP).expect("kit-swap is a valid Kit");
    s4mpler_ui::set_kit(&harness.ctx, kit_swap);
    harness.step();

    let found = instrument_pixels(&mut harness);
    assert!(
        found.is_empty(),
        "Instrument colours in the first frame after the swap, as (x, y, rgb): {found:?}"
    );
}
