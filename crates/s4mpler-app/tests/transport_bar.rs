//! Seam 4 of ADR-0010: the Play View's transport bar (#131) in the app on a simulated
//! device. It plays at 48 kHz in buffers of 128 frames, so at 120 BPM a quarter note lasts
//! 24 000 frames and a 1/16 Step 6000; every other frame below follows from those by hand.

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, ProjectDialogs, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Bars, Channels, Chop, ContentHash, Edit, Hit, OpenProject, PadId, PadSettings, PatternId,
    Project, Release, Source, SourceFrames, SourceId, Ticks, TimeSignature, Velocity, VoiceMode,
};
use support::{
    SimulatedDevice, show_chop_view, show_play_view, start_app, start_app_with_dialogs,
    start_app_with_project, start_app_with_project_rendered,
};

const RATE: u32 = 48_000;
/// The Pattern Play plays: the first one of a new Project.
const PATTERN: PatternId = PatternId(0);

fn a1() -> PadId {
    PadId::new(Bank::A, 1).expect("1 is a Pad number")
}

/// A Project with a Chop of `frames` frames at level 0.5 on Pad A1, released over `release`
/// seconds, and Hits of it at `ticks` of the first Pattern, at full velocity.
fn project(frames: usize, release: f32, ticks: &[u32]) -> (OpenProject, SourceAudio) {
    let mut project = OpenProject::new(Project::new());
    let length = SourceFrames(frames as u64);
    let id = SourceId(0);
    let mut edits = vec![
        Edit::AddSource(Source {
            id,
            file_name: "level.wav".to_owned(),
            content_hash: ContentHash("level".to_owned()),
            sample_rate: RATE,
            channels: Channels::Stereo,
            length,
        }),
        Edit::CreateChop {
            chop: Chop {
                source: id,
                start: SourceFrames(0),
                end: length,
            },
            selected: a1(),
            bank: Bank::A,
        },
        Edit::SetPadSettings {
            pad: a1(),
            settings: PadSettings {
                release: Release::new(release).expect("in range"),
                voice_mode: VoiceMode::Poly,
                ..PadSettings::default()
            },
        },
    ];
    edits.extend(ticks.iter().map(|&tick| Edit::AddHit {
        pattern: PATTERN,
        hit: Hit {
            tick: Ticks(tick),
            pad: a1(),
            velocity: Velocity::new(127).expect("in range"),
            length: Ticks(240),
        },
    }));
    for edit in edits {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), vec![[0.5; 2]; frames]);
    (project, SourceAudio::from([(id, audio)]))
}

fn start(
    device: &SimulatedDevice,
    (project, sources): (OpenProject, SourceAudio),
) -> Harness<'static, App> {
    start_app_with_project(device, project.project().clone(), sources)
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn undo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
}

/// The left channel of the next `buffers` buffers.
fn render(device: &SimulatedDevice, buffers: usize) -> Vec<f32> {
    (0..buffers)
        .flat_map(|_| device.render_buffer())
        .map(|[left, _]| left)
        .collect()
}

/// The frames at which `output` starts to sound after silence, or at its beginning.
fn onsets(output: &[f32]) -> Vec<usize> {
    (0..output.len())
        .filter(|&frame| output[frame] != 0.0 && (frame == 0 || output[frame - 1] == 0.0))
        .collect()
}

fn readout(harness: &Harness<'static, App>, name: &str) -> String {
    harness
        .get_by_label(name)
        .accesskit_node()
        .value()
        .expect("a Readout has a value")
}

fn type_value(harness: &mut Harness<'static, App>, name: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::TextInput, name)
        .set_text_value_accesskit(text);
    harness.run();
}

fn is_on(harness: &Harness<'static, App>, name: &str) -> bool {
    let toggled = harness.get_by_label(name).accesskit_node().toggled();
    toggled == Some(egui::accesskit::Toggled::True)
}

/// Presses (`true`) or releases the primary button at `pos`.
fn button(harness: &mut Harness<'static, App>, pos: egui::Pos2, pressed: bool, mods: Modifiers) {
    harness.event_modifiers(
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: mods,
        },
        mods,
    );
    harness.run();
}

#[test]
fn m2_ac_24_space_plays_the_current_pattern_in_a_loop_and_stop_releases_its_voices() {
    let device = SimulatedDevice::new();
    // One bar with a Hit at its start; the Chop lasts 100 frames.
    let mut harness = start(&device, project(100, 0.0, &[0]));
    assert!(render(&device, 1).iter().all(|&sample| sample == 0.0));

    let overdub = harness.get_by_label("OVERDUB, Return").rect();
    press(&mut harness, Key::Space);
    let played = render(&device, 1501);
    assert_eq!(onsets(&played), [0, 96_000, 192_000], "the bar loops");
    harness.get_by_label("STOP, Space");
    assert_eq!(
        harness.get_by_label("OVERDUB, Return").rect(),
        overdub,
        "STOP moves nothing beside it"
    );

    press(&mut harness, Key::Space);
    assert!(
        render(&device, 800).iter().all(|&sample| sample == 0.0),
        "nothing plays after stop, for longer than a bar"
    );
    harness.get_by_label("PLAY, Space");

    // A Chop of one second with a release of 100 ms: stop fades it rather than cutting it.
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(48_000, 0.1, &[0, 960]));
    press(&mut harness, Key::Space);
    let held = render(&device, 200);
    assert!((held[25_599] - 1.0).abs() < 1e-3, "both Hits' Voices sound");
    press(&mut harness, Key::Space);
    let released = render(&device, 40);
    assert!(
        released[..4700].windows(2).all(|pair| pair[1] < pair[0]),
        "every Voice fades from the next buffer on"
    );
    assert!(released[2400] > 0.0);
    assert!(
        released[4801..].iter().all(|&sample| sample == 0.0),
        "and is silent after its release, 4800 frames"
    );
}

#[test]
fn m2_ac_15_m2_ac_20_a_tempo_change_is_heard_from_the_next_buffer_and_undo_restores_it() {
    let device = SimulatedDevice::new();
    // A Hit on every quarter note of the bar.
    let mut harness = start(&device, project(50, 0.0, &[0, 960, 1920, 2880]));
    press(&mut harness, Key::Space);
    let mut played = render(&device, 1);

    type_value(&mut harness, "Tempo", "240");
    assert_eq!(readout(&harness, "Tempo"), "240.0 BPM");
    // 128 frames of the first quarter note are over: the other 23 872 last half as long.
    played.extend(render(&device, 94));
    assert_eq!(onsets(&played), [0, 12_064]);

    undo(&mut harness);
    assert_eq!(readout(&harness, "Tempo"), "120.0 BPM");
    assert_eq!(harness.state().project().tempo().tenths(), 1200);
    // 96 of the 12 000 frames of the second one are over: the other 11 904 last twice as long.
    played.extend(render(&device, 200));
    assert_eq!(onsets(&played), [0, 12_064, 12_160 + 23_808]);
}

#[test]
fn dragging_the_tempo_plays_at_once_and_is_one_edit() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(50, 0.0, &[0, 960]));
    let tempo = harness.get_by_label("Tempo").rect().center();
    press(&mut harness, Key::Space);
    let mut played = render(&device, 1);

    // 4 px a BPM, up.
    harness.event(egui::Event::PointerMoved(tempo));
    harness.run();
    button(&mut harness, tempo, true, Modifiers::NONE);
    for up in [200.0, 480.0] {
        harness.event(egui::Event::PointerMoved(tempo - vec2(0.0, up)));
        harness.run();
    }
    assert_eq!(readout(&harness, "Tempo"), "240.0 BPM");
    assert_eq!(
        harness.state().project().tempo().tenths(),
        1200,
        "not an edit before the drag ends"
    );
    played.extend(render(&device, 94));
    assert_eq!(onsets(&played), [0, 12_064], "the engine follows the drag");

    button(
        &mut harness,
        tempo - vec2(0.0, 480.0),
        false,
        Modifiers::NONE,
    );
    assert_eq!(harness.state().project().tempo().tenths(), 2400);
    undo(&mut harness);
    assert_eq!(harness.state().project().tempo().tenths(), 1200);
}

#[test]
fn undo_during_a_drag_of_the_tempo_ends_the_drag() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    type_value(&mut harness, "Tempo", "100");
    let tempo = harness.get_by_label("Tempo").rect().center();
    harness.event(egui::Event::PointerMoved(tempo));
    harness.run();
    button(&mut harness, tempo, true, Modifiers::NONE);
    harness.event(egui::Event::PointerMoved(tempo - vec2(0.0, 80.0)));
    harness.run();
    assert_eq!(readout(&harness, "Tempo"), "120.0 BPM");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.event(egui::Event::PointerMoved(tempo - vec2(0.0, 160.0)));
    harness.run();
    button(
        &mut harness,
        tempo - vec2(0.0, 160.0),
        false,
        Modifiers::NONE,
    );
    assert_eq!(harness.state().project().tempo().tenths(), 1200);
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(
        harness.state().project().tempo().tenths(),
        1000,
        "the drag made no edit, so redo still has its own"
    );
}

#[test]
fn the_tempo_takes_the_gestures_of_a_readout() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    let tempo = harness.get_by_label("Tempo").rect().center();
    let scroll = |harness: &mut Harness<'static, App>, unit, delta, modifiers| {
        harness.event_modifiers(
            egui::Event::MouseWheel {
                unit,
                delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers,
            },
            modifiers,
        );
        harness.run();
    };
    let line = egui::MouseWheelUnit::Line;

    harness.event(egui::Event::PointerMoved(tempo));
    harness.run();
    scroll(&mut harness, line, vec2(0.0, 1.0), Modifiers::NONE);
    assert_eq!(readout(&harness, "Tempo"), "121.0 BPM");
    // macOS makes a ⇧-scroll of a wheel horizontal.
    scroll(&mut harness, line, vec2(1.0, 0.0), Modifiers::SHIFT);
    assert_eq!(readout(&harness, "Tempo"), "121.1 BPM");
    // A trackpad sends many small moves: 40 of 3 points are three notches of 40 points.
    for _ in 0..40 {
        let point = egui::MouseWheelUnit::Point;
        scroll(&mut harness, point, vec2(0.0, 3.0), Modifiers::NONE);
    }
    assert_eq!(readout(&harness, "Tempo"), "124.1 BPM");

    // ⌥-click resets.
    harness
        .get_by_label("Tempo")
        .click_modifiers(Modifiers::ALT);
    harness.run();
    assert_eq!(readout(&harness, "Tempo"), "120.0 BPM");

    harness.get_by_label("Tempo").focus();
    harness.run();
    press(&mut harness, Key::ArrowUp);
    assert_eq!(readout(&harness, "Tempo"), "121.0 BPM");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    harness.run();
    assert_eq!(readout(&harness, "Tempo"), "120.9 BPM");

    // Typed values stay in the range and on tenths.
    for (typed, shown) in [
        ("93.7 bpm", "93.7 BPM"),
        ("93.74", "93.7 BPM"),
        ("12", "40.0 BPM"),
        ("999", "250.0 BPM"),
    ] {
        type_value(&mut harness, "Tempo", typed);
        assert_eq!(readout(&harness, "Tempo"), shown, "{typed} typed");
    }
}

#[test]
fn m2_ac_10_m_turns_the_metronome_on_and_off_during_playback() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(50, 0.0, &[]));
    press(&mut harness, Key::Space);
    assert!(
        render(&device, 100).iter().all(|&sample| sample == 0.0),
        "the Metronome is off when the app opens"
    );

    press(&mut harness, Key::M);
    assert!(is_on(&harness, "METRONOME, M"));
    let on = render(&device, 200);
    // From frame 12 800 to 38 400: the second beat is the only one, at 24 000.
    let (before, beat) = on.split_at(24_000 - 12_800);
    assert!(before.iter().all(|&sample| sample == 0.0));
    assert!(beat[..48].iter().any(|&sample| sample != 0.0), "a click");

    press(&mut harness, Key::M);
    assert!(!is_on(&harness, "METRONOME, M"));
    assert!(
        render(&device, 200).iter().all(|&sample| sample == 0.0),
        "no click on the third beat, at 48 000"
    );
}

/// The Metronome's volume scales its click, is undoable and is saved in the Project; whether
/// it is on is not.
#[test]
fn m2_ac_10_the_metronome_volume_is_undoable_and_survives_save_and_load() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Clicks.s4mpler");
    let device = SimulatedDevice::new();
    let dialog_target = target.clone();
    let opened = Rc::new(RefCell::new(0));
    let opens = Rc::clone(&opened);
    let mut harness = start_app_with_dialogs(
        &device,
        &temp.path().join("Untitled"),
        Vec::new(),
        move |_| {
            let open = dialog_target.clone();
            ProjectDialogs {
                pick_project: Box::new(move || {
                    *opens.borrow_mut() += 1;
                    Some(open.clone())
                }),
                pick_save_location: Box::new(move || Some(dialog_target.clone())),
                offer_restore: Box::new(|_| false),
                ..ProjectDialogs::default()
            }
        },
        Box::new(|_| Ok(())),
    );
    let peak = |harness: &mut Harness<'static, App>| {
        press(harness, Key::Space);
        let click = render(&device, 10);
        press(harness, Key::Space);
        render(&device, 10);
        click
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
    };
    press(&mut harness, Key::M);
    let full = peak(&mut harness);
    assert!(full > 0.0);

    type_value(&mut harness, "Metronome volume", "-6 dB");
    let halved = peak(&mut harness);
    // −6 dB is a gain of 10^(−6/20) = 0.501187.
    assert!((halved / full - 0.501_187).abs() < 1e-4, "{halved} {full}");
    undo(&mut harness);
    assert_eq!(readout(&harness, "Metronome volume"), "0 dB");
    assert!((peak(&mut harness) - full).abs() < 1e-6);

    type_value(&mut harness, "Metronome volume", "-6 dB");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    let saved = OpenProject::load(&target).expect("the saved Project loads");
    assert_eq!(saved.project().metronome_volume().decibels(), -6.0);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    show_play_view(&mut harness);
    assert_eq!(readout(&harness, "Metronome volume"), "0 dB");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    assert_eq!(*opened.borrow(), 1);
    show_play_view(&mut harness);
    assert_eq!(readout(&harness, "Metronome volume"), "\u{2212}6 dB");
    assert!((peak(&mut harness) / full - 0.501_187).abs() < 1e-4);
}

#[test]
fn position_follows_playback_by_the_devices_clock_and_reads_the_start_after_stop() {
    let device = SimulatedDevice::new();
    let (mut two_bars, sources) = project(50, 0.0, &[]);
    two_bars
        .apply(Edit::SetPatternBars {
            pattern: PATTERN,
            bars: Bars::new(2).expect("in range"),
        })
        .expect("the Pattern exists");
    let mut harness = start(&device, (two_bars, sources));
    // Playback starts at a frame other than the stream's first.
    render(&device, 7);
    assert_eq!(readout(&harness, "Position"), "1.1.1");

    press(&mut harness, Key::Space);
    assert_eq!(readout(&harness, "Position"), "1.1.1", "not rendered yet");
    render(&device, 1);
    // Frames the device has played since the start, by its clock.
    let mut at = 128;
    let mut position_at = |harness: &mut Harness<'static, App>, frame: u64| {
        // Whole buffers, then time between two of them.
        while at + 128 <= frame {
            device.render_buffer();
            at += 128;
        }
        device.let_time_pass(frame - at);
        harness.run();
        let shown = readout(harness, "Position");
        device.render_buffer();
        at += 128;
        shown
    };
    for (frame, expected) in [
        (5_990, "1.1.1"),
        (6_240, "1.1.2"),
        (23_990, "1.1.4"),
        (24_240, "1.2.1"),
        (95_990, "1.4.4"),
        (96_240, "2.1.1"),
        (191_990, "2.4.4"),
        (192_240, "1.1.1"),
        (198_240, "1.1.2"),
    ] {
        assert_eq!(position_at(&mut harness, frame), expected, "frame {frame}");
    }

    // 1/8T Steps last 8000 frames.
    harness
        .get_by_role_and_label(Role::RadioButton, "1/8T")
        .click();
    harness.run();
    assert_eq!(position_at(&mut harness, 192_000 + 15_990), "1.1.2");
    assert_eq!(position_at(&mut harness, 192_000 + 16_240), "1.1.3");
    // The Steps of the Grid are 1/16 while Quantize is off.
    // The Pad's filter has an option OFF too, below it.
    harness
        .query_all_by_role_and_label(Role::RadioButton, "OFF")
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .expect("Quantize has an option OFF")
        .click();
    harness.run();
    assert_eq!(position_at(&mut harness, 192_000 + 18_240), "1.1.4");

    press(&mut harness, Key::Space);
    assert_eq!(readout(&harness, "Position"), "1.1.1");
    render(&device, 3);
    harness.run();
    assert_eq!(readout(&harness, "Position"), "1.1.1");
}

/// In 6/8 a beat is an eighth, 12 000 frames, and 1/8T Steps last 8000: the second one, from
/// 8000 to 16 000, is split by the second beat.
#[test]
fn position_counts_the_steps_of_a_beat_that_starts_inside_one() {
    let device = SimulatedDevice::new();
    let (mut six_eight, sources) = project(50, 0.0, &[]);
    six_eight
        .apply(Edit::SetTimeSignature {
            pattern: PATTERN,
            time_signature: TimeSignature::SixEight,
        })
        .expect("the Pattern exists");
    let mut harness = start(&device, (six_eight, sources));
    harness
        .get_by_role_and_label(Role::RadioButton, "1/8T")
        .click();
    harness.run();
    press(&mut harness, Key::Space);
    render(&device, 1);

    let mut at = 128;
    for (frame, expected) in [
        (7_990, "1.1.1"),
        (8_010, "1.1.2"),
        (11_990, "1.1.2"),
        (12_010, "1.2.1"),
        (15_990, "1.2.1"),
        (16_010, "1.2.2"),
        (24_010, "1.3.1"),
    ] {
        device.let_time_pass(frame - at);
        at = frame;
        harness.run();
        assert_eq!(readout(&harness, "Position"), expected, "frame {frame}");
    }
}

#[test]
fn playback_goes_on_in_the_chop_view_where_space_keeps_its_role() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(50, 0.0, &[0, 960]));
    press(&mut harness, Key::Space);
    let mut played = render(&device, 1);

    show_chop_view(&mut harness);
    played.extend(render(&device, 199));
    assert_eq!(onsets(&played), [0, 24_000], "switching views plays on");
    // Space plays the Source, 50 frames at 0.5, and leaves the Pattern alone.
    press(&mut harness, Key::Space);
    let source = render(&device, 1);
    assert_eq!(onsets(&source), [0], "the Source plays");
    show_play_view(&mut harness);
    harness.get_by_label("STOP, Space");
}

#[test]
fn the_keys_of_the_transport_stay_with_the_control_or_the_text_that_uses_them() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);

    // Space on a focused toggle presses it, and doesn't play as well.
    harness.get_by_label("METRONOME, M").focus();
    harness.run();
    press(&mut harness, Key::Space);
    assert!(is_on(&harness, "METRONOME, M"));
    harness.get_by_label("PLAY, Space");

    // M typed into a Readout is text.
    harness.get_by_label("Tempo").focus();
    harness.run();
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::M);
    assert!(is_on(&harness, "METRONOME, M"));
    press(&mut harness, Key::Escape);
}

#[test]
fn a_transport_key_held_down_acts_once() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    let hold = |harness: &mut Harness<'static, App>, key| {
        for repeat in [false, true, true, true] {
            harness.event(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: Modifiers::NONE,
            });
            harness.run();
        }
        harness.key_up(key);
        harness.run();
    };
    hold(&mut harness, Key::Space);
    hold(&mut harness, Key::M);
    harness.get_by_label("STOP, Space");
    assert!(is_on(&harness, "METRONOME, M"));

    // Also when the key presses the control that has focus.
    harness.get_by_label("STOP, Space").focus();
    harness.run();
    hold(&mut harness, Key::Space);
    harness.get_by_label("PLAY, Space");
    hold(&mut harness, Key::Enter);
    harness.get_by_label("STOP, Space");
    harness.get_by_label("METRONOME, M").focus();
    harness.run();
    hold(&mut harness, Key::Space);
    assert!(!is_on(&harness, "METRONOME, M"));
}

/// The transport bar while the current Pattern plays, with the Metronome on.
#[test]
fn m2_transport_bar_playing_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = project(24_000, 0.0, &[0]);
    let mut harness = start_app_with_project_rendered(&device, project.project().clone(), sources);
    type_value(&mut harness, "Tempo", "93.7");
    press(&mut harness, Key::M);
    press(&mut harness, Key::Space);
    render(&device, 300);
    harness.run();

    harness.snapshot("m2_transport_bar_playing");
}
