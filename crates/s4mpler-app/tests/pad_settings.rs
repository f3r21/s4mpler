//! Seam 4 of ADR-0010: editing Pad Settings in the Play View of the app on a simulated
//! device (#39). Each edit changes what the Pad plays from the next buffer, and undo
//! and redo restore it (M1-AC-14 and M1-AC-21 from the app).

mod support;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{
    BUFFER_FRAMES, SimulatedDevice, at_full_velocity, show_pad_settings, start_app_with_project,
    wav::read_golden,
};

const SAMPLE_RATE: u32 = 48_000;
/// The Pad commands the engine's queue takes while the device renders nothing:
/// `COMMAND_QUEUE_CAPACITY` less `PLAYBACK_RESERVE` in `src/audio.rs`.
const PAD_COMMAND_ROOM: usize = 192 - 64;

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

/// The app opened with `project` on `device`, showing the Pad Settings.
fn start(
    device: &SimulatedDevice,
    project: Project,
    sources: SourceAudio,
) -> Harness<'static, App> {
    let mut harness = start_app_with_project(device, project, sources);
    show_pad_settings(&mut harness);
    harness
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

/// Fails unless `played`, by keys and taken to full velocity, matches `expected` within
/// `tolerance`, frame by frame.
fn assert_matches(played: &[[f32; 2]], expected: &[[f32; 2]], tolerance: f32, what: &str) {
    let played = at_full_velocity(played);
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
    let mut harness = start(&device, project, sources);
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
    let mut harness = start(&device, project, sources);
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
    let mut harness = start(&device, project, sources);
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
    let mut harness = start(&device, project, sources);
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

/// Sends the primary pointer button at `pos`, down or up, and runs a frame.
fn pointer_button(harness: &mut Harness<'_, App>, pos: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

/// Moves the pointer to `pos` and runs a frame.
fn pointer_to(harness: &mut Harness<'_, App>, pos: Pos2) {
    harness.event(Event::PointerMoved(pos));
    harness.run();
}

/// The volume Fader's value in dB, as AccessKit reports it.
fn volume(harness: &Harness<'_, App>) -> f64 {
    harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .accesskit_node()
        .numeric_value()
        .expect("a Fader reports its value")
}

/// A Fader dragged over several frames plays its value from the next buffer while the
/// drag lasts, and the whole drag is one edit: one undo returns to the value before it.
#[test]
fn m1_ac_21_a_dragged_fader_plays_at_once_and_is_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 48_000)]);
    let mut harness = start(&device, project, sources);
    let start = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();

    pointer_to(&mut harness, start);
    pointer_button(&mut harness, start, true);
    for step in 1..=4 {
        pointer_to(&mut harness, start - vec2(20.0 * step as f32, 0.0));
    }
    let dragged = volume(&harness);
    assert!(
        dragged < -3.0,
        "the drag turned the volume down to {dragged} dB"
    );
    assert_eq!(
        harness.state().project().pad(pad(1)).settings,
        s4mpler_project::PadSettings::default(),
        "the Project changes when the drag ends"
    );
    harness.key_press(Key::Num1);
    harness.run();
    let gain = 10_f64.powf(dragged / 20.0) as f32;
    assert_matches(
        &device.render_buffer(),
        &constant(0.5 * gain, BUFFER_FRAMES),
        1e-6,
        "the dragged volume",
    );

    pointer_button(&mut harness, start - vec2(80.0, 0.0), false);
    assert_eq!(
        f64::from(
            harness
                .state()
                .project()
                .pad(pad(1))
                .settings
                .volume
                .decibels()
        ),
        dragged,
        "the drag's value is the edit"
    );
    undo(&mut harness);
    assert_eq!(volume(&harness), 0.0, "one undo undoes the whole drag");
}

/// Pad Settings set while the device stalls, with the engine's queue full, are sent again
/// once the device renders, and the Pad's next press plays with them (#157).
#[test]
fn issue_157_pad_settings_the_full_queue_had_no_room_for_play_from_the_next_press() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 4800)]);
    let mut harness = start(&device, project, sources);
    // ⇧1 stops the silent Pad A1: commands that fill the queue without a sound, while the
    // device renders nothing.
    for _ in 0..=PAD_COMMAND_ROOM {
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    }
    harness.run();
    set_fader(&mut harness, "VOLUME", -6.0);

    device.render_buffer();

    let gain = 10_f32.powf(-6.0 / 20.0);
    assert_matches(
        &play_a1(&mut harness, &device, BUFFER_FRAMES),
        &constant(0.5 * gain, BUFFER_FRAMES),
        1e-6,
        "the volume set while the queue was full",
    );
}

/// ⌥-click resets a Fader to its default, as one undoable edit.
#[test]
fn m1_ac_21_option_click_resets_a_fader_to_its_default() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 4800)]);
    let mut harness = start(&device, project, sources);
    set_fader(&mut harness, "TUNE", 7.0);

    harness
        .get_by_role_and_label(Role::Slider, "TUNE")
        .click_modifiers(Modifiers::ALT);
    harness.run();

    let semitones = |harness: &Harness<'_, App>| {
        harness
            .state()
            .project()
            .pad(pad(1))
            .settings
            .semitones
            .get()
    };
    assert_eq!(semitones(&harness), 0, "⌥-click resets tune to 0 st");
    undo(&mut harness);
    assert_eq!(semitones(&harness), 7, "undo brings back +7 st");
}

/// The Play View with Pad A4 selected and Pad Settings like the approved mockup's
/// (`design/screens/m1/play-view.png`), in two columns: −3 dB, L10, −2 st, +15 ct, 5 ms attack, 180 ms
/// release, a low-pass at 3.5 kHz with 20 % resonance.
#[test]
fn m1_play_view_pad_settings_match_the_approved_snapshot() {
    let chops = (0..4).map(|_| sine(220.0, 24_000)).collect();
    let (project, sources) = project_of(chops);
    let mut project = OpenProject::new(project);
    let settings = s4mpler_project::PadSettings {
        volume: s4mpler_project::Volume::new(-3.0).expect("in range"),
        pan: s4mpler_project::Pan::new(-10).expect("in range"),
        semitones: s4mpler_project::Semitones::new(-2).expect("in range"),
        cents: s4mpler_project::Cents::new(15).expect("in range"),
        attack: s4mpler_project::Attack::new(0.005).expect("in range"),
        release: s4mpler_project::Release::new(0.18).expect("in range"),
        filter: s4mpler_project::Filter {
            filter_type: s4mpler_project::FilterType::LowPass,
            cutoff: s4mpler_project::Cutoff::new(3500.0).expect("in range"),
            resonance: s4mpler_project::Resonance::new(20.0).expect("in range"),
        },
        ..s4mpler_project::PadSettings::default()
    };
    project
        .apply(Edit::SetPadSettings {
            pad: pad(4),
            settings,
        })
        .expect("the Pad exists");
    let device = SimulatedDevice::new();
    let mut harness =
        support::start_app_with_project_rendered(&device, project.project().clone(), sources);
    show_pad_settings(&mut harness);
    harness.get_by_label("Pad A4, key 4, Chop 500 ms").click();
    harness.run();

    harness.snapshot("m1_play_view_pad_settings");
}

/// Every row of the Pad Settings panel, Sync included, and the panel's padding lie
/// inside the window above the shortcut bar.
#[test]
fn the_whole_pad_settings_panel_fits_the_window_above_the_shortcut_bar() {
    let (project, sources) = project_of(vec![sine(220.0, 24_000)]);
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project, sources);
    harness.get_by_label("Pad A1, key 1, Chop 500 ms").click();
    harness.run();
    let window = Rect::from_min_size(Pos2::ZERO, s4mpler_app::window_size());
    let space = s4mpler_ui::tokens().space;
    // The bar's inner margin lies above its keys.
    let bar_top = harness.get_by_label("⌘Z UNDO").rect().top() - space.s2;

    let faders = [
        "VOLUME",
        "PAN",
        "TUNE",
        "FINE",
        "ATTACK",
        "RELEASE",
        "CUTOFF",
        "RESONANCE",
    ]
    .map(|name| (name, Role::Slider));
    let options = [
        ("HIGH-PASS", Role::RadioButton),
        ("GATE", Role::RadioButton),
        ("POLY", Role::RadioButton),
        ("LOOP", Role::Button),
        ("REVERSE", Role::Button),
        ("8", Role::RadioButton),
        ("SYNC TO BPM", Role::Button),
    ];
    for (name, role) in faders.into_iter().chain(options) {
        let rect = harness.get_by_role_and_label(role, name).rect();
        assert!(
            window.contains_rect(rect),
            "{name} at {rect:?} lies inside the window {window:?}"
        );
        // The panel's padding and border, then the space between panels, stay visible
        // under its last row.
        assert!(
            rect.bottom() + 2.0 * space.s4 <= bar_top,
            "{name} at {rect:?}, the panel's padding and the space under the panel end \
             above the shortcut bar at {bar_top}"
        );
    }
}

/// Undo and redo during a drag of a Fader end the drag: what is left of it makes no edit,
/// and the redo history stays (#143). Also when the Fader is held where it was: egui calls
/// that a drag after a second.
#[test]
fn undo_or_redo_during_a_drag_of_a_fader_ends_the_drag_and_keeps_the_redo_history() {
    for moved in [vec2(-40.0, 0.0), vec2(0.0, 0.0)] {
        let device = SimulatedDevice::new();
        let (project, sources) = project_of(vec![constant(0.5, 48_000)]);
        let mut harness = start(&device, project, sources);
        for decibels in [-20.0, -30.0] {
            set_fader(&mut harness, "VOLUME", decibels);
        }
        let start = harness
            .get_by_role_and_label(Role::Slider, "VOLUME")
            .rect()
            .center();
        let mut drag_through = |command: fn(&mut Harness<'_, App>), expected: f64| {
            pointer_to(&mut harness, start);
            pointer_button(&mut harness, start, true);
            for _ in 0..5 {
                pointer_to(&mut harness, start + moved);
            }
            command(&mut harness);
            assert_eq!(volume(&harness), expected, "{moved}: the command's value");
            let end = start + moved + vec2(-40.0, 0.0);
            pointer_to(&mut harness, end);
            pointer_button(&mut harness, end, false);
            assert_eq!(volume(&harness), expected, "{moved}: the drag ended");
        };

        drag_through(undo, -20.0);
        drag_through(undo, 0.0);
        drag_through(redo, -20.0);
        redo(&mut harness);
        assert_eq!(volume(&harness), -30.0, "{moved}: the drags made no edit");
    }
}

/// With no edit to undo, ⌘Z during a drag of a Fader still ends it, and the Pad plays as the
/// Project has it again.
#[test]
fn undo_without_history_during_a_drag_of_a_fader_plays_the_projects_value_again() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 48_000)]);
    let mut harness = start(&device, project, sources);
    let start = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();
    pointer_to(&mut harness, start);
    pointer_button(&mut harness, start, true);
    pointer_to(&mut harness, start - vec2(80.0, 0.0));
    assert!(volume(&harness) < -3.0, "the drag turned the volume down");

    undo(&mut harness);
    pointer_button(&mut harness, start - vec2(80.0, 0.0), false);

    assert_eq!(volume(&harness), 0.0);
    harness.key_press(Key::Num1);
    harness.run();
    assert_matches(
        &device.render_buffer(),
        &constant(0.5, BUFFER_FRAMES),
        1e-6,
        "the Project's volume",
    );
}

/// The left end of the VOLUME track is silence, also for a drag from a typed volume below the
/// track's −60 dB, which the track shows at that same end.
#[test]
fn dragging_a_volume_below_the_track_to_its_left_end_silences_the_pad() {
    let device = SimulatedDevice::new();
    let (project, sources) = project_of(vec![constant(0.5, 48_000)]);
    let mut harness = start(&device, project, sources);
    type_value(&mut harness, "VOLUME", "-70");
    assert_eq!(volume(&harness), -70.0);
    let start = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();

    pointer_to(&mut harness, start);
    pointer_button(&mut harness, start, true);
    pointer_to(&mut harness, start + vec2(40.0, 0.0));
    pointer_to(&mut harness, start - vec2(40.0, 0.0));
    pointer_button(&mut harness, start - vec2(40.0, 0.0), false);

    let settings = harness.state().project().pad(pad(1)).settings;
    assert_eq!(settings.volume.decibels(), f32::NEG_INFINITY);
}
