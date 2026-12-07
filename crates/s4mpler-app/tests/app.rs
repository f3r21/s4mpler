//! Seam 4 of ADR-0010: the app on a simulated audio device.

mod support;

use std::collections::BTreeSet;

use eframe::egui::accesskit::Toggled;
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::SourceAudio;
use s4mpler_engine::{SampleRate, StereoBuffer, test_sound};
use s4mpler_project::{
    Bank, Channels, ChokeGroup, Chop, ContentHash, Edit, OpenProject, PadId, PadSettings, Project,
    Source, SourceFrames, SourceId, TriggerMode, VoiceMode,
};
use support::{
    BUFFER_FRAMES, SimulatedDevice, start_app, start_app_rendered, start_app_with_project,
    start_app_with_project_rendered, wav::read_golden,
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

/// Asserts that `buffer` starts with the `index`th Chop of [`chopped_project`].
fn assert_plays_chop(buffer: &[[f32; 2]], index: usize, what: &str) {
    let level = chop_level(index);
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
fn m0_ac_04_window_shows_the_app_name_and_pad_a1_with_the_test_sound() {
    let device = SimulatedDevice::new();
    let harness = start_app(&device);

    harness.get_by_label("S4MPLER");
    harness.get_by_label("Pad A1, key 1, Chop 250 ms");
}

#[test]
fn m0_ac_07_key_1_starts_the_test_sound_in_the_next_buffer() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    let silence = device.render_buffer();
    assert!(
        silence.iter().flatten().all(|&sample| sample == 0.0),
        "the app plays nothing before a key is pressed"
    );

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    let played = device.render_buffer();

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
    let mut harness = start_app(&device);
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
        .flat_map(|_| device.render_buffer())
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
    let mut harness = start_app(&device);
    let silence = device.render_buffer();
    assert_eq!(silence.len(), 512, "the app plays in the device's buffers");
    assert!(
        silence.iter().flatten().all(|&sample| sample == 0.0),
        "the app plays nothing before a key is pressed"
    );

    harness.key_press(eframe::egui::Key::Num1);
    harness.run();
    // 300 ms at 44.1 kHz: longer than the 250 ms test sound.
    let played: Vec<[f32; 2]> = (0..26).flat_map(|_| device.render_buffer()).collect();

    let test_sound = test_sound();
    let source = test_sound.frames();
    assert_eq!(
        played[0], source[0],
        "the test sound starts in the first buffer after the key"
    );
    // 100 ms in: frame 4410 at 44.1 kHz is frame 4800 of the 48 kHz test sound.
    for channel in 0..2 {
        let difference = (played[4410][channel] - source[4800][channel]).abs();
        assert!(
            difference <= 1e-6,
            "100 ms in, channel {channel}: played {:?}, test sound {:?}",
            played[4410],
            source[4800]
        );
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
    let mut harness = start_app(&device);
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
        assert!(
            (played - expected[0]).abs() <= 1.0 / 32_768.0,
            "frame {frame}: played {played}, test sound {}",
            expected[0]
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
    let mut harness = start_app(&device);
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
