//! Seam 4 of ADR-0010: editing Pad Settings in the Play View of the app on a simulated
//! device (#39). Each edit changes what the Pad plays from the next buffer, and undo
//! and redo restore it (M1-AC-14 and M1-AC-21 from the app).

mod support;

use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{BUFFER_FRAMES, SimulatedDevice, start_app_with_project, wav::read_golden};

const SAMPLE_RATE: u32 = 48_000;

fn pad(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("test Pads are 1 to 16")
}

/// A Project with one Chop on each Pad A1, A2, … in order, each holding all of the
/// matching entry of `chops` as its own Source at 48 kHz, with default Pad Settings.
fn project_of(chops: Vec<Vec<[f32; 2]>>) -> (Project, SourceAudio) {
    let mut project = OpenProject::new(Project::new());
    let mut audio = SourceAudio::new();
    for (index, frames) in chops.into_iter().enumerate() {
        let id = SourceId(index as u32);
        let length = frames.len() as u64;
        project
            .apply(Edit::AddSource(Source {
                id,
                file_name: format!("generated {index}.wav"),
                content_hash: ContentHash(format!("generated {index}")),
                sample_rate: SAMPLE_RATE,
                channels: Channels::Stereo,
                length: SourceFrames(length),
            }))
            .expect("the Source is new");
        let number = u8::try_from(index + 1).expect("at most 16 Chops");
        project
            .apply(Edit::CreateChop {
                chop: Chop {
                    source: id,
                    start: SourceFrames(0),
                    end: SourceFrames(length),
                },
                selected: pad(number),
                bank: Bank::A,
            })
            .expect("the Pad is empty");
        audio.insert(
            id,
            StereoBuffer::new(SampleRate::from_hz(SAMPLE_RATE), frames),
        );
    }
    (project.project().clone(), audio)
}

/// `length` frames of a sine at `frequency` Hz and amplitude 0.5 on both channels: the
/// Chop the engine's goldens of M1-AC-14 were rendered from.
fn sine(frequency: f64, length: usize) -> Vec<[f32; 2]> {
    (0..length)
        .map(|n| {
            let phase = std::f64::consts::TAU * frequency * n as f64 / f64::from(SAMPLE_RATE);
            [(0.5 * phase.sin()) as f32; 2]
        })
        .collect()
}

/// `length` frames at `level` on both channels.
fn constant(level: f32, length: usize) -> Vec<[f32; 2]> {
    vec![[level; 2]; length]
}

/// Presses key 1, captures `frames` frames of what Pad A1 plays, then stops the Pad
/// with ⇧1 and lets the fade end, so the next press starts from silence.
fn play_a1(
    harness: &mut Harness<'_, App>,
    device: &SimulatedDevice,
    frames: usize,
) -> Vec<[f32; 2]> {
    harness.key_press(Key::Num1);
    harness.run();
    let mut played: Vec<[f32; 2]> = (0..frames.div_ceil(BUFFER_FRAMES))
        .flat_map(|_| device.render_buffer())
        .collect();
    played.truncate(frames);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    harness.run();
    device.render_buffer();
    device.render_buffer();
    played
}

/// Fails unless `played` matches `expected` within `tolerance`, frame by frame.
fn assert_matches(played: &[[f32; 2]], expected: &[[f32; 2]], tolerance: f32, what: &str) {
    assert_eq!(played.len(), expected.len(), "{what}: frame count");
    for (frame, (played, expected)) in played.iter().zip(expected).enumerate() {
        for channel in 0..2 {
            let difference = (played[channel] - expected[channel]).abs();
            assert!(
                difference <= tolerance,
                "{what}: frame {frame}, channel {channel}: played {}, expected {}",
                played[channel],
                expected[channel]
            );
        }
    }
}

/// The golden of the engine's offline render seam for `name`.
fn golden(name: &str) -> Vec<[f32; 2]> {
    let path = format!(
        "{}/../s4mpler-engine/tests/golden/{name}.wav",
        env!("CARGO_MANIFEST_DIR")
    );
    let golden = read_golden(path.as_ref());
    assert_eq!(golden.sample_rate(), SampleRate::from_hz(SAMPLE_RATE));
    golden.frames().to_vec()
}

fn undo(harness: &mut Harness<'_, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
}

fn redo(harness: &mut Harness<'_, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
}

/// Sets the Fader named `name` of the Pad Settings panel to `value`, as assistive
/// technologies do.
fn set_fader(harness: &mut Harness<'_, App>, name: &str, value: f64) {
    harness
        .get_by_role_and_label(Role::Slider, name)
        .set_value_accesskit(value);
    harness.run();
}

/// Types `text` into the Readout of the Fader named `name` and confirms it.
fn type_value(harness: &mut Harness<'_, App>, name: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::TextInput, name)
        .set_text_value_accesskit(text);
    harness.run();
}

/// Clicks the option or toggle labelled `label` of the Pad Settings panel.
fn click(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).click();
    harness.run();
}

/// One M1-AC-14 golden from the app: `edit` sets Pad A1's Pad Settings in the Play
/// View; Pad A1 then plays the golden `name`; undo brings back the plain Chop
/// (`chop`), redo the golden again.
fn assert_edit_plays_golden(
    chop: Vec<[f32; 2]>,
    name: &str,
    edit: impl FnOnce(&mut Harness<'_, App>),
    edits: usize,
) {
    let expected = golden(name);
    let frames = expected.len();
    let plain: Vec<[f32; 2]> = chop
        .iter()
        .copied()
        .chain(std::iter::repeat([0.0; 2]))
        .take(frames)
        .collect();
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![chop]);
    let mut harness = start_app_with_project(&device, project, sources);
    assert_matches(&play_a1(&mut harness, &device, frames), &plain, 1e-6, name);

    edit(&mut harness);
    assert_matches(
        &play_a1(&mut harness, &device, frames),
        &expected,
        1e-5,
        name,
    );

    for _ in 0..edits {
        undo(&mut harness);
    }
    assert_eq!(
        harness.state().project().pad(pad(1)).settings,
        s4mpler_project::PadSettings::default(),
        "{name}: undo restores the Pad Settings"
    );
    assert_matches(&play_a1(&mut harness, &device, frames), &plain, 1e-6, name);

    for _ in 0..edits {
        redo(&mut harness);
    }
    assert_matches(
        &play_a1(&mut harness, &device, frames),
        &expected,
        1e-5,
        name,
    );
}

#[test]
fn m1_ac_14_volume_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_volume",
        |harness| set_fader(harness, "VOLUME", 6.0),
        1,
    );
}

#[test]
fn m1_ac_14_pan_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_pan",
        |harness| type_value(harness, "PAN", "L30"),
        1,
    );
}

#[test]
fn m1_ac_14_tune_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_tune",
        |harness| {
            set_fader(harness, "TUNE", -5.0);
            set_fader(harness, "FINE", 37.0);
        },
        2,
    );
}

#[test]
fn m1_ac_14_attack_typed_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_attack",
        |harness| type_value(harness, "ATTACK", "50 ms"),
        1,
    );
}

#[test]
fn m1_ac_14_reverse_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_reverse",
        |harness| {
            click(harness, Role::Button, "REVERSE");
            set_fader(harness, "TUNE", 3.0);
        },
        2,
    );
}

#[test]
fn m1_ac_14_loop_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 2000),
        "m1_ac_14_loop",
        |harness| click(harness, Role::Button, "LOOP"),
        1,
    );
}

#[test]
fn m1_ac_14_low_pass_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_low_pass",
        |harness| {
            click(harness, Role::RadioButton, "LOW-PASS");
            type_value(harness, "CUTOFF", "300 Hz");
            set_fader(harness, "RESONANCE", 40.0);
        },
        3,
    );
}

#[test]
fn m1_ac_14_high_pass_set_in_the_play_view_plays_the_golden_and_undoes() {
    assert_edit_plays_golden(
        sine(440.0, 4800),
        "m1_ac_14_high_pass",
        |harness| {
            click(harness, Role::RadioButton, "HIGH-PASS");
            type_value(harness, "CUTOFF", "2k");
            type_value(harness, "RESONANCE", "40");
        },
        3,
    );
}

/// Gate and a 10 ms release, set in the Play View: Pad A1 sounds while key 1 is held,
/// then falls linearly from 0.5 to silence over 480 frames; undo makes it a One-shot
/// again, which plays on after the key goes up.
#[test]
fn m1_ac_14_gate_and_release_set_in_the_play_view_release_the_pad_and_undo() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 4800)]);
    let mut harness = start_app_with_project(&device, project, sources);
    click(&mut harness, Role::RadioButton, "GATE");
    set_fader(&mut harness, "RELEASE", 0.01);

    let hold_and_release = |harness: &mut Harness<'_, App>| {
        harness.key_down(Key::Num1);
        harness.run();
        let mut played = device.render_buffer();
        harness.key_up(Key::Num1);
        harness.run();
        played.extend((0..5).flat_map(|_| device.render_buffer()));
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
        harness.run();
        device.render_buffer();
        device.render_buffer();
        played
    };
    let released: Vec<[f32; 2]> = (0..6 * BUFFER_FRAMES)
        .map(|frame| {
            let into_release = frame.saturating_sub(BUFFER_FRAMES);
            let level = 0.5 * 480_usize.saturating_sub(into_release) as f32 / 480.0;
            [level; 2]
        })
        .collect();
    assert_matches(&hold_and_release(&mut harness), &released, 1e-6, "Gate");

    undo(&mut harness);
    undo(&mut harness);
    assert_matches(
        &hold_and_release(&mut harness),
        &constant(0.5, 6 * BUFFER_FRAMES),
        1e-6,
        "One-shot after undo",
    );
}

/// Poly, set in the Play View: a second press of a sounding Pad A1 layers a second
/// Voice; after undo, Mono, it fades the first out within 2 ms (96 frames).
#[test]
fn m1_ac_14_poly_set_in_the_play_view_layers_voices_and_undoes() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.25, 4800)]);
    let mut harness = start_app_with_project(&device, project, sources);
    click(&mut harness, Role::RadioButton, "POLY");

    let press_twice = |harness: &mut Harness<'_, App>| {
        harness.key_press(Key::Num1);
        harness.run();
        device.render_buffer();
        harness.key_press(Key::Num1);
        harness.run();
        let played = device.render_buffer();
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
        harness.run();
        device.render_buffer();
        device.render_buffer();
        played
    };
    assert_matches(
        &press_twice(&mut harness)[96..],
        &constant(0.5, BUFFER_FRAMES - 96),
        1e-6,
        "two Poly Voices",
    );

    undo(&mut harness);
    assert_matches(
        &press_twice(&mut harness)[96..],
        &constant(0.25, BUFFER_FRAMES - 96),
        1e-6,
        "one Mono Voice",
    );
}

/// Choke Group 1, set in the Play View on Pads A1 and A2: starting A2 fades A1 out
/// within 2 ms (96 frames); after undo of A1's Choke Group, both sound.
#[test]
fn m1_ac_14_choke_group_set_in_the_play_view_chokes_and_undoes() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.1, 4800), constant(0.2, 4800)]);
    let mut harness = start_app_with_project(&device, project, sources);
    let let_it_end = |harness: &mut Harness<'_, App>, key| {
        harness.key_press_modifiers(Modifiers::SHIFT, key);
        harness.run();
        device.render_buffer();
        device.render_buffer();
    };
    // Selecting a Pad with a click plays it.
    harness.get_by_label("Pad A2, key 2, Chop 100 ms").click();
    harness.run();
    let_it_end(&mut harness, Key::Num2);
    click(&mut harness, Role::RadioButton, "1");
    harness.get_by_label("Pad A1, key 1, Chop 100 ms").click();
    harness.run();
    let_it_end(&mut harness, Key::Num1);
    click(&mut harness, Role::RadioButton, "1");

    let one_then_two = |harness: &mut Harness<'_, App>| {
        harness.key_press(Key::Num1);
        harness.run();
        device.render_buffer();
        harness.key_press(Key::Num2);
        harness.run();
        let played = device.render_buffer();
        let_it_end(harness, Key::Num1);
        let_it_end(harness, Key::Num2);
        played
    };
    assert_matches(
        &one_then_two(&mut harness)[96..],
        &constant(0.2, BUFFER_FRAMES - 96),
        1e-6,
        "A2 chokes A1",
    );

    undo(&mut harness);
    assert_matches(
        &one_then_two(&mut harness)[96..],
        &constant(0.3, BUFFER_FRAMES - 96),
        1e-6,
        "A1 in no Choke Group",
    );
}
