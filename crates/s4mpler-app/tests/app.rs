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

#[test]
fn m0_ac_08_window_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_rendered(&device);

    harness.snapshot("m0_ac_08_main_window");
}
