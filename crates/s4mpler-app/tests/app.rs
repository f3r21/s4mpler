//! Seam 4 of ADR-0010: the app on a simulated audio device.

mod support;

use egui_kittest::kittest::Queryable as _;
use s4mpler_engine::test_sound;
use support::{BUFFER_FRAMES, SimulatedDevice, start_app, start_app_rendered};

#[test]
fn m0_ac_04_window_shows_the_app_name_and_one_pad() {
    let device = SimulatedDevice::new();
    let harness = start_app(&device);

    harness.get_by_label("S4MPLER");
    harness.get_by_label("Pad A1, key 1");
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
    let mut golden = hound::WavReader::open(GOLDEN).expect("open the M0-AC-06 golden WAV");
    assert_eq!(golden.spec().channels, 2, "the golden is stereo");
    assert_eq!(golden.spec().sample_rate, 48_000, "the golden is at 48 kHz");
    let golden: Vec<f32> = golden
        .samples::<f32>()
        .collect::<Result<_, _>>()
        .expect("read the golden samples");
    let buffers = golden.len() / 2 / BUFFER_FRAMES;

    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    harness.get_by_label("Pad A1, key 1");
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

#[test]
fn m0_ac_08_window_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_rendered(&device);

    harness.snapshot("m0_ac_08_main_window");
}
