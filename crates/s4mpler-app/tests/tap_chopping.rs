//! Seam 4 of ADR-0010: Tap Chopping in the Chop View, on a simulated audio device.
//!
//! The device renders only when a test asks, so the buffers rendered between two key
//! presses set where the Source has played to: the key timing is simulated exactly.

mod support;

use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{BUFFER_FRAMES, SimulatedDevice, start_app_with_project};

const RATE: u64 = 48_000;
/// The Source lasts 1 s.
const SOURCE_FRAMES: u64 = RATE;
/// The Source is negative from here …
const FIRST_CROSSING: u64 = 17_000;
/// … to here, and positive elsewhere: its only two zero crossings.
const SECOND_CROSSING: u64 = 26_000;
/// The Chop that already sits on A2: 0.75 to 0.9 s.
const A2_CHOP: [u64; 2] = [36_000, 43_200];

fn pad(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("test Pads are 1 to 16")
}

/// Frame `frame` of the Source, the same on both channels: its sign flips only at the
/// two crossings, and its size grows with the frame, so every frame played tells where
/// it came from.
fn sample(frame: u64) -> f32 {
    let size = 0.1 + 0.8 * frame as f32 / SOURCE_FRAMES as f32;
    if (FIRST_CROSSING..SECOND_CROSSING).contains(&frame) {
        -size
    } else {
        size
    }
}

/// A Project with one 1 s stereo Source at 48 kHz and a Chop of it on A2, so the Pad
/// after A1 is taken.
fn project() -> (Project, SourceAudio) {
    let mut project = OpenProject::new(Project::new());
    project
        .apply(Edit::AddSource(Source {
            id: SourceId(0),
            file_name: "crossings.wav".to_owned(),
            content_hash: ContentHash("crossings".to_owned()),
            sample_rate: RATE as u32,
            channels: Channels::Stereo,
            length: SourceFrames(SOURCE_FRAMES),
        }))
        .expect("the Source is new");
    project
        .apply(Edit::CreateChop {
            chop: Chop {
                source: SourceId(0),
                start: SourceFrames(A2_CHOP[0]),
                end: SourceFrames(A2_CHOP[1]),
            },
            selected: pad(2),
            bank: Bank::A,
        })
        .expect("A2 is empty");
    let audio = (0..SOURCE_FRAMES)
        .map(|frame| [sample(frame), sample(frame)])
        .collect();
    let mut sources = SourceAudio::new();
    sources.insert(
        SourceId(0),
        StereoBuffer::new(SampleRate::from_hz(RATE as u32), audio),
    );
    (project.project().clone(), sources)
}

/// The app with [`project`], in the Chop View with Pad A1 selected, once the peaks are
/// built.
fn chop_view(device: &SimulatedDevice) -> Harness<'static, App> {
    let (project, sources) = project();
    let mut harness = start_app_with_project(device, project, sources);
    press(&mut harness, Key::Tab);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !harness.state().waveforms_ready() {
        assert!(Instant::now() < deadline, "the peaks are built within 30 s");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run();
    harness
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

/// Lets the device play `buffers` buffers of the Source.
fn play_buffers(device: &SimulatedDevice, buffers: usize) {
    for _ in 0..buffers {
        device.render_buffer();
    }
}

/// Stops the Source with Space, and lets the device play the buffer that stops it.
fn stop(harness: &mut Harness<'static, App>, device: &SimulatedDevice) {
    press(harness, Key::Space);
    device.render_buffer();
    harness.run();
}

/// The frame the Source has played to after `buffers` buffers from its start.
fn after(buffers: usize) -> u64 {
    (buffers * BUFFER_FRAMES) as u64
}

fn chop_on(harness: &Harness<'static, App>, number: u8) -> Option<[u64; 2]> {
    let chop = harness.state().project().pad(pad(number)).chop?;
    assert_eq!(chop.source, SourceId(0), "the Chop is of the shown Source");
    Some([chop.start.0, chop.end.0])
}

/// Plays `key` once and returns the first buffer the device plays, then stops the Pad.
fn play(harness: &mut Harness<'static, App>, device: &SimulatedDevice, key: Key) -> Vec<[f32; 2]> {
    press(harness, key);
    let played = device.render_buffer();
    harness.key_press_modifiers(Modifiers::SHIFT, key);
    harness.run();
    play_buffers(device, 2);
    played
}

/// Whether `played` starts with the Source's frames from `start` on.
fn plays_from(played: &[[f32; 2]], start: u64) -> bool {
    played[..4]
        .iter()
        .enumerate()
        .all(|(offset, frame)| frame[0] == sample(start + offset as u64))
}

/// Taps T at 40, 100 and 133 buffers into the Source and stops it at 180.
fn tap_three_times(harness: &mut Harness<'static, App>, device: &SimulatedDevice) {
    tap_three_times_late(harness, device, 0);
}

/// Taps T `late` frames of time after the 40th, 100th and 133rd buffer of the Source,
/// before the device asks for the next, and stops it at 180.
fn tap_three_times_late(harness: &mut Harness<'static, App>, device: &SimulatedDevice, late: u64) {
    press(harness, Key::Space);
    for buffers in [40, 60, 33] {
        play_buffers(device, buffers);
        // The UI sees where the Source is before the key, as it would between frames.
        harness.run();
        device.let_time_pass(late);
        press(harness, Key::T);
    }
    play_buffers(device, 47);
    stop(harness, device);
}

#[test]
fn m1_ac_09_n_taps_and_a_stop_make_n_chops_on_consecutive_pads() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    tap_three_times(&mut harness, &device);

    // The third tap, at 17 024, lies 24 frames (0.5 ms) after a crossing: it snaps.
    // The others have no crossing within 5 ms.
    assert_eq!(
        chop_on(&harness, 1),
        Some([after(40), after(100)]),
        "the first Chop lands on the selected, empty A1"
    );
    assert_eq!(
        chop_on(&harness, 3),
        Some([after(100), FIRST_CROSSING]),
        "the second lands on the next empty Pad, A3, past A2's Chop"
    );
    assert_eq!(
        chop_on(&harness, 4),
        Some([FIRST_CROSSING, after(180)]),
        "the stop ends the third, on A4"
    );
    assert_eq!(chop_on(&harness, 2), Some(A2_CHOP), "A2 keeps its Chop");
    assert_eq!(chop_on(&harness, 5), None, "three taps make three Chops");
}

#[test]
fn m1_ac_09_chops_made_by_tapping_play_from_their_pads_right_away() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    tap_three_times(&mut harness, &device);

    for (key, start) in [
        (Key::Num1, after(40)),
        (Key::Num3, after(100)),
        (Key::Num4, FIRST_CROSSING),
    ] {
        let played = play(&mut harness, &device, key);
        assert!(
            plays_from(&played, start),
            "{key:?} plays its Chop from frame {start}: {:?}",
            &played[..2]
        );
    }
}

#[test]
fn m1_ac_09_with_snap_off_taps_stay_where_they_were_pressed() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_role_and_label(Role::Button, "SNAP").click();
    harness.run();

    tap_three_times(&mut harness, &device);

    assert_eq!(chop_on(&harness, 3), Some([after(100), after(133)]));
    assert_eq!(chop_on(&harness, 4), Some([after(133), after(180)]));
}

/// A tap lands where the playhead is when T is pressed, by the device's clock, not
/// where the last buffer left it: pressed 100 frames (about 2 ms) into a buffer, it
/// cuts 100 frames further on.
#[test]
fn m1_ac_09_a_tap_cuts_at_the_playhead_when_t_is_pressed() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_role_and_label(Role::Button, "SNAP").click();
    harness.run();

    tap_three_times_late(&mut harness, &device, 100);

    assert_eq!(
        chop_on(&harness, 1),
        Some([after(40) + 100, after(100) + 100])
    );
    assert_eq!(
        chop_on(&harness, 3),
        Some([after(100) + 100, after(133) + 100])
    );
    // The stop ends the last Chop where the Source stopped: at the next buffer.
    assert_eq!(chop_on(&harness, 4), Some([after(133) + 100, after(180)]));
}

#[test]
fn m1_ac_21_each_chop_made_by_tapping_is_one_undoable_command() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    tap_three_times(&mut harness, &device);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(chop_on(&harness, 4), None, "⌘Z takes back the last Chop");
    assert!(
        chop_on(&harness, 1).is_some() && chop_on(&harness, 3).is_some(),
        "and only that one"
    );
    let played = play(&mut harness, &device, Key::Num4);
    assert!(
        played.iter().flatten().all(|&s| s == 0.0),
        "A4 is silent again"
    );

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(chop_on(&harness, 4), Some([FIRST_CROSSING, after(180)]));
}

#[test]
fn m1_ac_09_t_makes_no_chop_while_the_source_is_stopped() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let before = harness.state().project().clone();

    press(&mut harness, Key::T);
    press(&mut harness, Key::Space);
    play_buffers(&device, 10);
    stop(&mut harness, &device);
    press(&mut harness, Key::T);

    assert_eq!(
        *harness.state().project(),
        before,
        "taps while stopped and a stop with no tap make no Chop"
    );
}

#[test]
fn the_tap_chop_button_taps_like_t_while_the_source_plays() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let button = |harness: &Harness<'static, App>| {
        harness
            .get_by_role_and_label(Role::Button, "TAP CHOP, T")
            .accesskit_node()
            .is_disabled()
    };
    assert!(button(&harness), "TAP CHOP is disabled while stopped");

    press(&mut harness, Key::Space);
    assert!(!button(&harness), "and enabled while the Source plays");
    play_buffers(&device, 40);
    harness
        .get_by_role_and_label(Role::Button, "TAP CHOP, T")
        .click();
    harness.run();
    play_buffers(&device, 60);
    stop(&mut harness, &device);

    assert_eq!(chop_on(&harness, 1), Some([after(40), after(100)]));
}
