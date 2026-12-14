//! Seam 4 of ADR-0010: the Play View's Grid (#132) in the app on a simulated device. It plays
//! at 48 kHz in buffers of 128 frames, so at 120 BPM a 1/16 Step lasts 6000 frames and a bar
//! of 4/4 96 000, 750 buffers; every other frame below follows from those by hand. A quarter
//! note is 960 ticks, so a 1/16 Step is 240.

mod support;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{self, Event, Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Bars, Channels, ChokeGroup, Chop, ContentHash, Edit, Hit, OpenProject, PadId,
    PadSettings, Pattern, PatternId, Project, Source, SourceFrames, SourceId, SwingResolution,
    Ticks, TimeSignature, TriggerMode, Velocity, VoiceMode,
};
use support::{
    SimulatedDevice, show_chop_view, show_play_view, start_app, start_app_with_project,
    start_app_with_project_rendered,
};

const RATE: u32 = 48_000;
/// The current Pattern: the first one of a new Project.
const PATTERN: PatternId = PatternId(0);

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("test Pads are 1 to 16")
}

fn a(number: u8) -> PadId {
    pad(Bank::A, number)
}

/// A Hit of `pad` at `tick`, at full velocity and one 1/16 Step long.
fn hit(pad: PadId, tick: u32) -> Hit {
    Hit {
        tick: Ticks(tick),
        pad,
        velocity: Velocity::new(127).expect("in range"),
        length: Ticks(240),
    }
}

/// A Project with a Chop of 50 frames at level 0.5 on Pad A1, with `hits` in its Pattern
/// after `edits`.
fn project(edits: Vec<Edit>, hits: &[Hit]) -> (Project, SourceAudio) {
    let (id, frames) = (SourceId(0), 50);
    let length = SourceFrames(frames as u64);
    let source = Edit::AddSource(Source {
        id,
        file_name: "level.wav".to_owned(),
        content_hash: ContentHash("level".to_owned()),
        sample_rate: RATE,
        channels: Channels::Stereo,
        length,
    });
    let chop = Edit::CreateChop {
        chop: Chop {
            source: id,
            start: SourceFrames(0),
            end: length,
        },
        selected: a(1),
        bank: Bank::A,
    };
    let hits = hits.iter().map(|&hit| Edit::AddHit {
        pattern: PATTERN,
        hit,
    });
    let mut project = OpenProject::new(Project::new());
    for edit in [source, chop].into_iter().chain(edits).chain(hits) {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), vec![[0.5; 2]; frames]);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

fn set_bars(bars: u8) -> Edit {
    Edit::SetPatternBars {
        pattern: PATTERN,
        bars: Bars::new(bars).expect("in range"),
    }
}

fn start(
    device: &SimulatedDevice,
    (project, sources): (Project, SourceAudio),
) -> Harness<'static, App> {
    start_app_with_project(device, project, sources)
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn undo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
}

fn redo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
}

/// Clicks the option labelled `label` of the group named `group`: 1/8 and 1/16 are options
/// both of Quantize and of Swing.
fn choose(harness: &mut Harness<'static, App>, group: &str, label: &str) {
    harness
        .get_by_label(group)
        .get_by_role_and_label(Role::RadioButton, label)
        .click();
    harness.run();
}

fn click_at(harness: &mut Harness<'static, App>, pos: Pos2) {
    harness.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    harness.run();
}

fn pattern(harness: &Harness<'static, App>) -> Pattern {
    let project = harness.state().project();
    project.pattern(PATTERN).expect("the Pattern").clone()
}

/// The Hits of the current Pattern as Pad, tick, velocity and length.
fn hits(harness: &Harness<'static, App>) -> Vec<(PadId, u32, u8, u32)> {
    let pattern = pattern(harness);
    let hits = pattern.hits.iter();
    hits.map(|hit| (hit.pad, hit.tick.0, hit.velocity.get(), hit.length.0))
        .collect()
}

/// How many Pads, its rows, and Steps, its columns, the Grid says it has.
fn pads_and_steps(harness: &Harness<'static, App>) -> String {
    let node = harness.get_by_label("Grid").accesskit_node();
    node.description().expect("it counts them")
}

/// The middle of Step `step` of the row of Pad `name`, where the Pattern has `steps` Steps
/// that all fit the Grid.
fn step_at(harness: &Harness<'static, App>, name: &str, step: usize, steps: usize) -> Pos2 {
    let grid = harness.get_by_label("Grid").rect();
    let row = harness.get_by_label(&format!("Row {name}")).rect();
    let x = grid.left() + grid.width() * (step as f32 + 0.5) / steps as f32;
    pos2(x, row.center().y)
}

/// The left channel of the next `buffers` buffers, the app following each.
fn play(harness: &mut Harness<'static, App>, device: &SimulatedDevice, buffers: usize) -> Vec<f32> {
    let mut left = Vec::new();
    for _ in 0..buffers {
        left.extend(device.render_buffer().iter().map(|[left, _]| *left));
        harness.step();
    }
    left
}

/// The frames at which `output` starts to sound after silence, or at its beginning.
fn onsets(output: &[f32]) -> Vec<usize> {
    (0..output.len())
        .filter(|&frame| output[frame] != 0.0 && (frame == 0 || output[frame - 1] == 0.0))
        .collect()
}

fn swing(harness: &Harness<'static, App>) -> String {
    let node = harness.get_by_role_and_label(Role::TextInput, "Swing");
    node.accesskit_node()
        .value()
        .expect("a Readout has a value")
}

#[test]
fn m2_ac_13_the_grid_has_a_row_per_pad_of_the_bank_and_selects_the_pad_of_a_clicked_row() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[]));
    let keys = [
        "1", "2", "3", "4", "Q", "W", "E", "R", "A", "S", "D", "F", "Z", "X", "C", "V",
    ];
    for bank in ["A", "B"] {
        let mut above = f32::NEG_INFINITY;
        for (index, key) in keys.iter().enumerate() {
            let name = format!("{bank}{}", index + 1);
            let row = harness.get_by_label(&format!("Row {name}")).rect();
            assert!(row.top() > above, "{name} is under the row before it");
            above = row.bottom();
            harness.get_by_label_contains(&format!("Pad {name}, key {key}"));
        }
        assert_eq!(pads_and_steps(&harness), "16 Pads, 16 Steps");
        press(&mut harness, Key::ArrowRight);
    }

    press(&mut harness, Key::ArrowLeft);
    harness.get_by_label("Row B7").click();
    harness.run();
    for name in ["Pad B7, key E", "Row B7"] {
        let toggled = harness.get_by_label(name).accesskit_node().toggled();
        assert_eq!(toggled, Some(Toggled::True), "{name} is selected");
    }
    assert!(
        device
            .render_buffer()
            .iter()
            .all(|frame| *frame == [0.0; 2]),
        "a row doesn't play its Pad"
    );
}

#[test]
fn m2_ac_13_the_grid_has_the_steps_of_every_resolution_and_pattern_length() {
    // Steps in 1, 2, 3 and 4 bars; the last one of 7/8 at 1/4 and at 1/8T may be cut.
    let signatures = [
        (
            "3/4",
            [
                ("OFF", [12, 24, 36, 48]),
                ("1/4", [3, 6, 9, 12]),
                ("1/8", [6, 12, 18, 24]),
                ("1/16", [12, 24, 36, 48]),
                ("1/32", [24, 48, 72, 96]),
                ("1/8T", [9, 18, 27, 36]),
                ("1/16T", [18, 36, 54, 72]),
            ],
        ),
        (
            "4/4",
            [
                ("OFF", [16, 32, 48, 64]),
                ("1/4", [4, 8, 12, 16]),
                ("1/8", [8, 16, 24, 32]),
                ("1/16", [16, 32, 48, 64]),
                ("1/32", [32, 64, 96, 128]),
                ("1/8T", [12, 24, 36, 48]),
                ("1/16T", [24, 48, 72, 96]),
            ],
        ),
        (
            "5/4",
            [
                ("OFF", [20, 40, 60, 80]),
                ("1/4", [5, 10, 15, 20]),
                ("1/8", [10, 20, 30, 40]),
                ("1/16", [20, 40, 60, 80]),
                ("1/32", [40, 80, 120, 160]),
                ("1/8T", [15, 30, 45, 60]),
                ("1/16T", [30, 60, 90, 120]),
            ],
        ),
        (
            "6/8",
            [
                ("OFF", [12, 24, 36, 48]),
                ("1/4", [3, 6, 9, 12]),
                ("1/8", [6, 12, 18, 24]),
                ("1/16", [12, 24, 36, 48]),
                ("1/32", [24, 48, 72, 96]),
                ("1/8T", [9, 18, 27, 36]),
                ("1/16T", [18, 36, 54, 72]),
            ],
        ),
        (
            "7/8",
            [
                ("OFF", [14, 28, 42, 56]),
                ("1/4", [4, 7, 11, 14]),
                ("1/8", [7, 14, 21, 28]),
                ("1/16", [14, 28, 42, 56]),
                ("1/32", [28, 56, 84, 112]),
                ("1/8T", [11, 21, 32, 42]),
                ("1/16T", [21, 42, 63, 84]),
            ],
        ),
    ];
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    for (signature, resolutions) in signatures {
        choose(&mut harness, "Time Signature", signature);
        for bars in 1..=4 {
            choose(&mut harness, "Bars", &bars.to_string());
            for (resolution, steps) in resolutions {
                choose(&mut harness, "Quantize", resolution);
                assert_eq!(
                    pads_and_steps(&harness),
                    format!("16 Pads, {} Steps", steps[bars - 1]),
                    "{bars} bars of {signature} at {resolution}"
                );
            }
        }
    }
}

#[test]
fn m2_ac_13_m2_ac_20_a_click_adds_a_hit_one_step_long_and_removes_it() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[]));
    // Resolution, Steps in the bar, the Step clicked, and its tick and length by hand.
    let cases = [
        ("1/16", 16, 5, 1200, 240),
        ("OFF", 16, 15, 3600, 240),
        ("1/4", 4, 2, 1920, 960),
        ("1/8", 8, 3, 1440, 480),
        ("1/32", 32, 31, 3720, 120),
        ("1/8T", 12, 4, 1280, 320),
        ("1/16T", 24, 1, 160, 160),
    ];
    for (resolution, steps, step, tick, length) in cases {
        choose(&mut harness, "Quantize", resolution);
        let at = step_at(&harness, "A3", step, steps);
        click_at(&mut harness, at);
        let added = [(a(3), tick, 100, length)];
        assert_eq!(hits(&harness), added, "at {resolution}");
        harness.get_by_role_and_label(Role::Button, "Row A3");
        let row = harness.get_by_label("Row A3").accesskit_node().toggled();
        assert_eq!(row, Some(Toggled::True), "the click selects the Pad");

        undo(&mut harness);
        assert!(hits(&harness).is_empty(), "undo at {resolution}");
        redo(&mut harness);
        assert_eq!(hits(&harness), added, "redo at {resolution}");

        click_at(&mut harness, at);
        assert!(hits(&harness).is_empty(), "removed at {resolution}");
        undo(&mut harness);
        assert_eq!(hits(&harness), added, "undo of removing at {resolution}");
        redo(&mut harness);
        assert!(hits(&harness).is_empty());
    }
    assert!(
        device
            .render_buffer()
            .iter()
            .all(|frame| *frame == [0.0; 2]),
        "the Grid plays no Pad"
    );
}

#[test]
fn m2_ac_13_hits_show_at_their_stored_ticks_with_the_length_only_a_gate_pad_has() {
    let gate = Edit::SetPadSettings {
        pad: a(2),
        settings: PadSettings {
            trigger_mode: TriggerMode::Gate,
            ..PadSettings::default()
        },
    };
    let mut long = hit(a(2), 960);
    long.length = Ticks(720);
    let mut one_shot = hit(a(1), 960);
    one_shot.length = Ticks(720);
    let mut past_the_end = hit(a(2), 3600);
    past_the_end.length = Ticks(960);
    // Tick 1300 is on no Step of 1/16.
    let device = SimulatedDevice::new();
    let mut harness = start(
        &device,
        project(vec![gate], &[long, one_shot, past_the_end, hit(a(3), 1300)]),
    );
    let check = |harness: &Harness<'static, App>| {
        let grid = harness.get_by_label("Grid").rect();
        let per_tick = grid.width() / 3840.0;
        for (name, tick, length) in [
            ("Hit A2 1.2.1", 960.0, 720.0),
            ("Hit A1 1.2.1", 960.0, 240.0),
            ("Hit A2 1.4.4", 3600.0, 240.0),
            ("Hit A3 1.2.2", 1300.0, 240.0),
        ] {
            let rect = harness.get_by_label(name).rect();
            let left = grid.left() + tick * per_tick;
            assert!((rect.left() - left).abs() < 0.1, "{name} at {rect:?}");
            // One point short of its end, so the next line stays in view.
            let width = length * per_tick - 1.0;
            assert!((rect.width() - width).abs() < 0.1, "{name} is {rect:?}");
        }
    };
    check(&harness);

    // Swing moves Hits only when they play.
    harness
        .get_by_role_and_label(Role::TextInput, "Swing")
        .set_text_value_accesskit("75");
    harness.run();
    assert_eq!(pattern(&harness).swing.amount.get(), 75);
    check(&harness);

    // A Hit off the Steps is removed where it shows, not where its Step starts.
    let off_grid = harness.get_by_label("Hit A3 1.2.2").rect();
    click_at(&mut harness, off_grid.right_center() - vec2(2.0, 0.0));
    assert!(hits(&harness).iter().all(|(pad, ..)| *pad != a(3)));
}

#[test]
fn m2_ac_11_hits_added_and_removed_while_the_pattern_plays_are_heard_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[hit(a(1), 0)]));
    harness.key_press(Key::Space);
    harness.step();
    let mut played = play(&mut harness, &device, 100);

    // Beat 3, ahead of the playhead in this pass, sounds only from the next one.
    let beat_3 = step_at(&harness, "A1", 8, 16);
    let click = |harness: &mut Harness<'static, App>| {
        harness.event(Event::PointerMoved(beat_3));
        for pressed in [true, false] {
            harness.event(Event::PointerButton {
                pos: beat_3,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        for _ in 0..3 {
            harness.step();
        }
    };
    click(&mut harness);
    assert_eq!(hits(&harness).len(), 2);
    // To a tenth of the second pass.
    played.extend(play(&mut harness, &device, 725));
    click(&mut harness);
    assert_eq!(hits(&harness).len(), 1);
    // The same of the third, then undo brings the Hit back for the fourth.
    played.extend(play(&mut harness, &device, 750));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.step();
    played.extend(play(&mut harness, &device, 750));
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.step();
    played.extend(play(&mut harness, &device, 1425));
    let bar = 96_000;
    assert_eq!(
        onsets(&played),
        [
            0,
            bar,
            bar + 48_000,
            2 * bar,
            3 * bar,
            3 * bar + 48_000,
            4 * bar
        ]
    );
}

#[test]
fn m2_ac_11_a_pattern_shortened_while_it_plays_loops_shorter_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(
        &device,
        project(vec![set_bars(2)], &[hit(a(1), 0), hit(a(1), 3840)]),
    );
    harness.key_press(Key::Space);
    harness.step();
    let mut played = play(&mut harness, &device, 800);
    assert!(
        harness.query_by_label("Grid playhead").is_some(),
        "the Grid shows the second bar"
    );

    harness
        .get_by_label("Bars")
        .get_by_role_and_label(Role::RadioButton, "1")
        .click();
    for _ in 0..3 {
        harness.step();
    }
    assert_eq!(hits(&harness).len(), 1);
    assert!(
        harness.query_by_label("Grid playhead").is_none(),
        "the pass that sounds is past the Pattern's new end"
    );
    let position = harness.get_by_label("Position").accesskit_node().value();
    assert_eq!(
        position.as_deref(),
        Some("2.1.2"),
        "Position stays in the pass"
    );

    played.extend(play(&mut harness, &device, 1600));
    // The second Hit of the first pass had sounded before the edit.
    assert_eq!(onsets(&played), [0, 96_000, 192_000, 288_000]);
    harness.get_by_label("Grid playhead");
}

#[test]
fn m2_ac_16_m2_ac_20_shortening_says_how_many_hits_went_and_undo_restores_them() {
    let ticks = [0, 3600, 3840, 4800, 5760, 6720, 7200, 7440];
    let all: Vec<Hit> = ticks.iter().map(|&tick| hit(a(1), tick)).collect();
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![set_bars(2)], &all));
    let full = pattern(&harness);

    choose(&mut harness, "Bars", "1");
    assert_eq!(pattern(&harness).bars.get(), 1);
    assert_eq!(hits(&harness).len(), 2);
    let message = "Pattern 01: 6 Hits past the new end removed. ⌘Z restores them.";
    harness.get_by_label(message);
    let shortened = pattern(&harness);
    undo(&mut harness);
    assert_eq!(pattern(&harness), full);
    assert!(harness.query_by_label(message).is_none(), "undone");
    redo(&mut harness);
    assert_eq!(pattern(&harness), shortened);
    undo(&mut harness);

    // Two bars of 7/8 end at 6720; of 5/4 at 9600, so nothing goes.
    choose(&mut harness, "Time Signature", "7/8");
    assert_eq!(hits(&harness).len(), 5);
    harness.get_by_label("Pattern 01: 3 Hits past the new end removed. ⌘Z restores them.");
    let shortened = pattern(&harness);
    undo(&mut harness);
    assert_eq!(pattern(&harness), full);
    redo(&mut harness);
    assert_eq!(pattern(&harness), shortened);
    undo(&mut harness);
    assert_eq!(pattern(&harness), full);
    choose(&mut harness, "Time Signature", "5/4");
    assert_eq!(
        pattern(&harness).time_signature,
        TimeSignature::FiveFour,
        "5/4 is set"
    );
    assert_eq!(hits(&harness).len(), 8);
    assert!(
        harness
            .query_by_label_contains("past the new end")
            .is_none()
    );
    undo(&mut harness);

    // One Hit, at 7440, in the last Step.
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![set_bars(2)], &[hit(a(1), 7440)]));
    choose(&mut harness, "Bars", "1");
    harness.get_by_label("Pattern 01: 1 Hit past the new end removed. ⌘Z restores it.");
}

#[test]
fn m2_ac_16_the_message_goes_with_the_next_edit_as_undo_no_longer_restores_the_hits() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![set_bars(2)], &[hit(a(1), 7440)]));
    choose(&mut harness, "Bars", "1");
    harness.get_by_label_contains("past the new end");
    harness
        .get_by_role_and_label(Role::TextInput, "Tempo")
        .set_text_value_accesskit("90");
    harness.run();
    assert!(
        harness
            .query_by_label_contains("past the new end")
            .is_none()
    );
}

#[test]
fn both_right_panels_fit_the_narrowest_window_and_a_narrower_screen_does_not_crash() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[]));
    let least = s4mpler_app::window_min_size().x;
    let height = s4mpler_app::window_size().y;
    harness.set_size(vec2(least, height));
    harness.run();
    let fits = |harness: &Harness<'static, App>, group: &str| {
        let group = harness.get_by_label(group);
        let options = group.get_all_by_role(Role::RadioButton);
        let right = options.map(|option| option.rect().right());
        let right = right.fold(0.0, f32::max);
        let edge = least - 2.0 * s4mpler_ui::tokens().space.s4;
        assert!(0.0 < right && right <= edge, "{right} of {edge}");
    };
    fits(&harness, "Quantize");
    fits(&harness, "Swing resolution");
    press(&mut harness, Key::G);
    fits(&harness, "Choke Group");

    harness.set_size(vec2(900.0, height));
    harness.run();
    press(&mut harness, Key::G);
}

#[test]
fn m2_ac_20_swing_is_a_whole_percent_and_each_change_is_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    assert_eq!(swing(&harness), "50 %");
    let type_swing = |harness: &mut Harness<'static, App>, text: &str| {
        harness
            .get_by_role_and_label(Role::TextInput, "Swing")
            .set_text_value_accesskit(text);
        harness.run();
    };
    type_swing(&mut harness, "56.4");
    assert_eq!(swing(&harness), "56 %");
    type_swing(&mut harness, "90");
    assert_eq!(swing(&harness), "75 %", "at most 75 %");
    undo(&mut harness);
    assert_eq!(pattern(&harness).swing.amount.get(), 56);

    choose(&mut harness, "Swing resolution", "1/8");
    assert_eq!(pattern(&harness).swing.resolution, SwingResolution::Eighth);
    assert_eq!(pattern(&harness).swing.amount.get(), 56);
    undo(&mut harness);
    assert_eq!(
        pattern(&harness).swing.resolution,
        SwingResolution::Sixteenth
    );
    redo(&mut harness);
    assert_eq!(pattern(&harness).swing.resolution, SwingResolution::Eighth);
    undo(&mut harness);

    // A drag is one edit, also when the Grid goes away during it.
    let from = harness
        .get_by_role_and_label(Role::TextInput, "Swing")
        .rect()
        .center();
    harness.drag_at(from);
    harness.run();
    for step in 1..=4 {
        harness.hover_at(from - vec2(0.0, 10.0 * step as f32));
        harness.run();
    }
    assert_eq!(pattern(&harness).swing.amount.get(), 56, "still dragging");
    let dragged = swing(&harness);
    assert_ne!(dragged, "56 %");
    press(&mut harness, Key::G);
    harness.drop_at(from - vec2(0.0, 40.0));
    harness.run();
    press(&mut harness, Key::G);
    assert_eq!(swing(&harness), dragged);
    let amount = pattern(&harness).swing.amount.get();
    assert_eq!(format!("{amount} %"), dragged);
    undo(&mut harness);
    assert_eq!(pattern(&harness).swing.amount.get(), 56);
}

#[test]
fn m2_ac_22_every_bank_with_hits_has_a_marker_while_playing_and_stopped() {
    let device = SimulatedDevice::new();
    let hits = [hit(a(1), 0), hit(pad(Bank::C, 16), 240)];
    let mut harness = start(&device, project(Vec::new(), &hits));
    let marked = |harness: &Harness<'static, App>| {
        ["A", "B", "C", "D"].map(|bank| {
            let marked = format!("{bank}, Hits in Pattern");
            let has = harness.query_by_label(&marked).is_some();
            assert_ne!(has, harness.query_by_label(bank).is_some(), "Bank {bank}");
            has
        })
    };
    assert_eq!(marked(&harness), [true, false, true, false]);

    harness.key_press(Key::Space);
    harness.step();
    play(&mut harness, &device, 10);
    assert_eq!(marked(&harness), [true, false, true, false], "playing");

    // Its button shows Bank D, whose first Hit brings its marker.
    harness
        .get_by_role_and_label(Role::RadioButton, "D")
        .click();
    for _ in 0..3 {
        harness.step();
    }
    let at = step_at(&harness, "D2", 0, 16);
    harness.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    for _ in 0..3 {
        harness.step();
    }
    assert_eq!(marked(&harness), [true, false, true, true]);
    harness.key_press(Key::Space);
    harness.step();
    play(&mut harness, &device, 2);
    harness.run();
    undo(&mut harness);
    assert_eq!(marked(&harness), [true, false, true, false], "stopped");
}

#[test]
fn the_grid_shows_and_edits_the_pattern_the_list_chose_and_no_playhead_of_a_deleted_one() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[hit(a(1), 0)]));
    harness.get_by_label("Hit A1 1.1.1");
    harness.get_by_role_and_label(Role::Button, "NEW").click();
    harness.run();
    harness.get_by_label("Pattern 02 · Pattern 2 · Bank A");
    assert!(harness.query_by_label("Hit A1 1.1.1").is_none());
    let at = step_at(&harness, "A2", 4, 16);
    click_at(&mut harness, at);
    let patterns = |harness: &Harness<'static, App>| {
        let patterns = harness.state().project().patterns().iter();
        patterns
            .map(|pattern| pattern.hits.len())
            .collect::<Vec<_>>()
    };
    assert_eq!(patterns(&harness), [1, 1]);
    harness.get_by_label("Hit A2 1.2.1");

    harness.key_press(Key::Space);
    harness.step();
    play(&mut harness, &device, 100);
    harness.get_by_label("Grid playhead");
    harness
        .get_by_role_and_label(Role::Button, "DELETE")
        .click();
    for _ in 0..3 {
        harness.step();
    }
    harness.get_by_label("Hit A1 1.1.1");
    assert!(
        harness.query_by_label("Grid playhead").is_none(),
        "the pass of the deleted Pattern goes on"
    );
    play(&mut harness, &device, 700);
    harness.get_by_label("Grid playhead");
}

#[test]
fn g_and_the_tabs_switch_the_right_panel_between_the_grid_and_the_pad_settings() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[]));
    let shows_grid = |harness: &Harness<'static, App>| {
        let grid = harness.query_by_label("Grid").is_some();
        let volume = harness
            .query_by_role_and_label(Role::Slider, "VOLUME")
            .is_some();
        assert_ne!(grid, volume, "one of the two shows");
        grid
    };
    assert!(shows_grid(&harness), "the Grid shows first");
    harness.get_by_label("Pattern 01 · Pattern 1 · Bank A");
    press(&mut harness, Key::G);
    assert!(!shows_grid(&harness));
    harness.get_by_label("Pad A1");
    press(&mut harness, Key::G);
    assert!(shows_grid(&harness));
    for (tab, grid) in [("PAD SETTINGS", false), ("GRID", true)] {
        harness
            .get_by_role_and_label(Role::RadioButton, tab)
            .click();
        harness.run();
        assert_eq!(shows_grid(&harness), grid, "{tab}");
    }

    press(&mut harness, Key::G);
    show_chop_view(&mut harness);
    press(&mut harness, Key::G);
    show_play_view(&mut harness);
    assert!(!shows_grid(&harness), "G is a key of the Play View only");
}

#[test]
fn a_fader_dragged_while_g_shows_the_grid_keeps_its_value_as_one_edit() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[]));
    press(&mut harness, Key::G);
    let from = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();
    harness.drag_at(from);
    harness.run();
    harness.hover_at(from - vec2(40.0, 0.0));
    harness.run();
    press(&mut harness, Key::G);
    harness.drop_at(from - vec2(40.0, 0.0));
    harness.run();
    let volume = |harness: &Harness<'static, App>| {
        let settings = harness.state().project().pad(a(1)).settings;
        settings.volume.decibels()
    };
    assert!(volume(&harness) < -1.0);
    undo(&mut harness);
    assert_eq!(volume(&harness), 0.0);
}

/// The part of the window that the Grid's Steps show in.
fn steps_in_view(harness: &Harness<'static, App>) -> Rect {
    let label = harness.get_by_label("Row A1").rect();
    let tokens = s4mpler_ui::tokens();
    let space = tokens.space;
    // The window's margin, then the panel's border and padding.
    let right = s4mpler_app::window_size().x - 2.0 * space.s4 - tokens.size.stroke;
    Rect::from_x_y_ranges(label.right() + space.s1..=right, label.y_range())
}

#[test]
fn steps_that_do_not_fit_scroll_under_fixed_labels_and_turn_the_page_with_the_playhead() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![set_bars(4)], &[hit(a(1), 0)]));
    choose(&mut harness, "Quantize", "1/32");
    let least = s4mpler_ui::tokens().component.grid_step_min_w;
    let grid = harness.get_by_label("Grid").rect();
    let view = steps_in_view(&harness);
    assert!((grid.width() - 128.0 * least).abs() < 0.1, "{grid:?}");
    assert!((grid.left() - view.left()).abs() < 0.1, "from the start");

    harness.key_press(Key::Space);
    harness.step();
    let label = harness.get_by_label("Row A1").rect();
    let mut pages = vec![grid.left()];
    // Four bars, and into the next pass.
    for buffer in 0..3010 {
        play(&mut harness, &device, 1);
        // The page turns in the frame after the playhead left it.
        harness.step();
        let playhead = harness
            .query_by_label("Grid playhead")
            .unwrap_or_else(|| panic!("buffer {buffer}: the playhead is in view"))
            .rect();
        assert!(
            view.x_range().contains(playhead.left()),
            "buffer {buffer}: {playhead:?} in {view:?}"
        );
        let left = harness.get_by_label("Grid").rect().left();
        if pages.last() != Some(&left) {
            pages.push(left);
        }
        assert_eq!(harness.get_by_label("Row A1").rect(), label);
    }
    // 40 whole Steps of 16 px fit the 654 px in view, so a page is 640 px. The last one ends
    // with the Pattern: 128 Steps are 2048 px, 1394 more than fit.
    let expected = [0.0, 640.0, 1280.0, 1394.0, 0.0];
    assert_eq!(pages.len(), expected.len(), "{pages:?}");
    for (left, scrolled) in pages.iter().zip(expected) {
        assert!((view.left() - left - scrolled).abs() < 1.0, "{pages:?}");
    }

    // Scrolled away from the playhead, the Grid stays where the user put it.
    harness.hover_at(view.center());
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(-700.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    play(&mut harness, &device, 60);
    let left = harness.get_by_label("Grid").rect().left();
    assert!(left < view.left() - 500.0, "scrolled to {left}");
    play(&mut harness, &device, 60);
    assert_eq!(harness.get_by_label("Grid").rect().left(), left);
}

#[test]
fn the_grid_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[hit(a(2), 500)]));
    harness.get_by_label("Grid").focus();
    harness.run();
    let cursor = |harness: &Harness<'static, App>| {
        let node = harness.get_by_label("Grid").accesskit_node();
        node.value().expect("it names the focused Step")
    };
    assert_eq!(cursor(&harness), "A1 1.1.1, empty");
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(cursor(&harness), "A1 1.1.1, empty", "the first Step");
    for _ in 0..2 {
        press(&mut harness, Key::ArrowRight);
    }
    press(&mut harness, Key::ArrowDown);
    assert_eq!(cursor(&harness), "A2 1.1.3, Hit", "the off-grid Hit in it");
    press(&mut harness, Key::Enter);
    assert!(hits(&harness).is_empty());
    press(&mut harness, Key::Space);
    assert_eq!(hits(&harness), [(a(2), 480, 100, 240)]);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(cursor(&harness), "A1 1.1.3, empty");
    harness.get_by_label("PLAY, Space");

    // Steps out of view scroll into it.
    choose(&mut harness, "Bars", "4");
    choose(&mut harness, "Quantize", "1/32");
    harness.get_by_label("Grid").focus();
    harness.run();
    for _ in 0..200 {
        harness.key_press(Key::ArrowRight);
    }
    harness.run();
    assert_eq!(cursor(&harness), "A1 4.4.8, empty");
    let (grid, view) = (harness.get_by_label("Grid").rect(), steps_in_view(&harness));
    assert!((grid.right() - view.right()).abs() < 1.0, "{grid:?}");
}

/// The Play View with a Pattern like the approved mockup's (`design/screens/m2/play-view.png`).
fn mockup() -> (Project, SourceAudio) {
    let (id, frames) = (SourceId(0), 24_000);
    let chop = |number: u8| Edit::CreateChop {
        chop: Chop {
            source: id,
            start: SourceFrames(0),
            end: SourceFrames(frames as u64 / u64::from(number)),
        },
        selected: a(number),
        bank: Bank::A,
    };
    let settings = |number, settings| Edit::SetPadSettings {
        pad: a(number),
        settings,
    };
    let choke_group = ChokeGroup::new(1).expect("1 is a Choke Group");
    let mut project = OpenProject::new(Project::new());
    let mut edits = vec![
        Edit::AddSource(Source {
            id,
            file_name: "Strings and keys.aiff".to_owned(),
            content_hash: ContentHash("strings".to_owned()),
            sample_rate: RATE,
            channels: Channels::Stereo,
            length: SourceFrames(frames as u64),
        }),
        set_bars(2),
    ];
    edits.extend((1..=9).map(chop));
    edits.extend([
        settings(
            2,
            PadSettings {
                trigger_mode: TriggerMode::Gate,
                looping: true,
                ..PadSettings::default()
            },
        ),
        settings(
            7,
            PadSettings {
                choke_group,
                ..PadSettings::default()
            },
        ),
        // Every mode at once.
        settings(
            8,
            PadSettings {
                trigger_mode: TriggerMode::Gate,
                voice_mode: VoiceMode::Poly,
                looping: true,
                reverse: true,
                choke_group,
                ..PadSettings::default()
            },
        ),
    ]);
    let mut add = |pad, tick, velocity, length| {
        edits.push(Edit::AddHit {
            pattern: PATTERN,
            hit: Hit {
                tick: Ticks(tick),
                pad,
                velocity: Velocity::new(velocity).expect("in range"),
                length: Ticks(length),
            },
        });
    };
    for bar in [0, 3840] {
        for (step, velocity) in [(0, 127), (6, 104), (10, 96)] {
            add(a(1), bar + 240 * step, velocity, 240);
        }
        add(a(2), bar + 960, 100, 960);
        for beat in [1, 3] {
            add(a(7), bar + 960 * beat, 110, 240);
        }
        for eighth in 0..8 {
            let velocity = if eighth % 2 == 0 { 100 } else { 45 };
            add(a(9), bar + 480 * eighth, velocity, 240);
        }
    }
    // Recorded with Quantize off.
    add(a(4), 790, 72, 240);
    add(pad(Bank::C, 5), 0, 100, 240);
    for edit in edits {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = (0..frames)
        .map(|frame| {
            let level = 0.8 * (1.0 - frame as f32 / frames as f32).powi(2);
            let sample = level * (frame as f32 * 0.02).sin();
            [sample, sample * 0.9]
        })
        .collect();
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), audio);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

#[test]
fn m2_play_view_grid_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = mockup();
    let mut harness = start_app_with_project_rendered(&device, project, sources);
    harness.get_by_label("Row A7").click();
    harness.run();
    // The pointer away from the row's hover.
    harness.hover_at(Pos2::ZERO);
    harness.run();

    harness.snapshot("m2_play_view_grid");
}

/// Two bars at 1/32 on the playhead's page, and the message about Hits removed.
#[test]
fn m2_play_view_grid_playing_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = mockup();
    let mut harness = start_app_with_project_rendered(&device, project, sources);
    choose(&mut harness, "Time Signature", "7/8");
    choose(&mut harness, "Quantize", "1/32");
    harness.hover_at(Pos2::ZERO);
    harness.key_press(Key::Space);
    harness.step();
    // The message goes after 6 s of frames, so the app follows only where it ends.
    for _ in 0..1000 {
        device.render_buffer();
    }
    for _ in 0..4 {
        harness.step();
    }

    harness.snapshot("m2_play_view_grid_playing");
}

/// Pad `number` of Bank A in Gate mode.
fn gate(number: u8) -> Edit {
    Edit::SetPadSettings {
        pad: a(number),
        settings: PadSettings {
            trigger_mode: TriggerMode::Gate,
            ..PadSettings::default()
        },
    }
}

/// `hit` at `velocity`.
fn at_velocity(hit: Hit, velocity: u8) -> Hit {
    Hit {
        velocity: Velocity::new(velocity).expect("in range"),
        ..hit
    }
}

/// Presses or releases the primary button at `pos`, and follows for a few frames: a Pattern
/// that plays keeps `Harness::run` from ending.
fn button(harness: &mut Harness<'static, App>, pos: Pos2, pressed: bool, modifiers: Modifiers) {
    harness.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    });
    steps(harness);
}

fn move_to(harness: &mut Harness<'static, App>, pos: Pos2) {
    harness.event(Event::PointerMoved(pos));
    steps(harness);
}

fn steps(harness: &mut Harness<'static, App>) {
    for _ in 0..3 {
        harness.step();
    }
}

/// Presses at `from` and moves by each of `moves` in turn, without releasing; returns where
/// the pointer is.
fn drag(harness: &mut Harness<'static, App>, from: Pos2, moves: &[egui::Vec2]) -> Pos2 {
    move_to(harness, from);
    button(harness, from, true, Modifiers::NONE);
    let mut at = from;
    for &by in moves {
        at += by;
        move_to(harness, at);
    }
    at
}

/// [`drag`], then a release.
fn drag_and_drop(harness: &mut Harness<'static, App>, from: Pos2, moves: &[egui::Vec2]) {
    let at = drag(harness, from, moves);
    button(harness, at, false, Modifiers::NONE);
}

/// Holds or lets go of ⇧.
fn hold_shift(harness: &mut Harness<'static, App>, held: bool) {
    let modifiers = if held {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    harness.event(Event::ModifiersChanged(modifiers));
    harness.step();
}

fn value_of(harness: &Harness<'static, App>, name: &str) -> String {
    let node = harness.get_by_label(name).accesskit_node();
    node.value().expect("it has a value")
}

/// A point on the right edge of the Hit named `name`, which drags its length.
fn right_edge(harness: &Harness<'static, App>, name: &str) -> Pos2 {
    harness.get_by_label(name).rect().right_center() - vec2(1.0, 0.0)
}

/// Points per tick, where the whole Pattern of `length` ticks fits the Grid.
fn per_tick(harness: &Harness<'static, App>, length: f32) -> f32 {
    harness.get_by_label("Grid").rect().width() / length
}

#[test]
fn m2_ac_20_dragging_a_hit_or_its_bar_in_the_lane_sets_its_velocity_as_one_edit() {
    let device = SimulatedDevice::new();
    let start_hits = [at_velocity(hit(a(3), 960), 60), hit(a(1), 0)];
    // In the Grid, where the drag also selects the Pad, and in the lane of that Pad.
    for name in ["Hit A3 1.2.1", "Velocity A3 1.2.1"] {
        let mut harness = start(&device, project(Vec::new(), &start_hits));
        if name.starts_with("Velocity") {
            harness.get_by_label("Row A3").click();
            harness.run();
        }
        let before = pattern(&harness);
        let from = harness.get_by_label(name).rect().center();
        // One step a point: 20 up, then 5 down.
        let at = drag(
            &mut harness,
            from,
            &[vec2(0.0, -8.0), vec2(0.0, -12.0), vec2(0.0, 5.0)],
        );
        assert_eq!(pattern(&harness), before, "{name}: no edit yet");
        assert_eq!(value_of(&harness, "Hit A3 1.2.1"), "velocity 75");
        assert_eq!(value_of(&harness, "Velocity A3 1.2.1"), "75");
        button(&mut harness, at, false, Modifiers::NONE);
        let dragged = [(a(1), 0, 127, 240), (a(3), 960, 75, 240)];
        assert_eq!(hits(&harness), dragged, "{name}");

        undo(&mut harness);
        assert_eq!(pattern(&harness), before, "{name}: one undo");
        redo(&mut harness);
        assert_eq!(hits(&harness), dragged, "{name}: redo");

        // It stays within 1 to 127.
        let from = harness.get_by_label(name).rect().center();
        drag_and_drop(&mut harness, from, &[vec2(0.0, -300.0)]);
        assert_eq!(hits(&harness)[1].2, 127);
        drag_and_drop(&mut harness, from, &[vec2(0.0, 300.0)]);
        assert_eq!(hits(&harness)[1].2, 1);
    }
}

#[test]
fn shift_makes_the_velocity_drag_a_tenth_as_fast() {
    let device = SimulatedDevice::new();
    let mut harness = start(
        &device,
        project(Vec::new(), &[at_velocity(hit(a(1), 0), 60)]),
    );
    let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
    hold_shift(&mut harness, true);
    drag_and_drop(&mut harness, from, &[vec2(0.0, -30.0), vec2(0.0, -20.0)]);
    hold_shift(&mut harness, false);
    assert_eq!(hits(&harness), [(a(1), 0, 65, 240)]);
}

#[test]
fn m2_ac_20_dragging_the_right_edge_of_a_gate_hit_sets_its_length_in_whole_steps() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![gate(2)], &[hit(a(2), 960)]));
    let name = "Hit A2 1.2.1";
    let step = 240.0 * per_tick(&harness, 3840.0);
    let before = pattern(&harness);
    let length = |harness: &Harness<'static, App>| hits(harness)[0].3;

    let from = right_edge(&harness, name);
    let at = drag(
        &mut harness,
        from,
        &[vec2(step, 0.0), vec2(1.3 * step, 4.0)],
    );
    assert_eq!(pattern(&harness), before, "no edit yet");
    let shown = harness.get_by_label(name).rect().width();
    assert!(
        (shown - (3.0 * step - 1.0)).abs() < 0.1,
        "3 Steps show: {shown}"
    );
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(
        hits(&harness),
        [(a(2), 960, 127, 720)],
        "the velocity stays"
    );
    undo(&mut harness);
    assert_eq!(pattern(&harness), before, "one undo");
    redo(&mut harness);
    assert_eq!(length(&harness), 720);

    // At most to the Pattern's end, 2880 ticks on, and at least one Step.
    let from = right_edge(&harness, name);
    drag_and_drop(&mut harness, from, &[vec2(30.0 * step, 0.0)]);
    assert_eq!(length(&harness), 2880);
    let from = right_edge(&harness, name);
    drag_and_drop(&mut harness, from, &[vec2(-30.0 * step, 0.0)]);
    assert_eq!(length(&harness), 240);

    // ⇧: whole ticks, a tenth as fast. 10 Steps' width is one Step, 240 ticks.
    let from = right_edge(&harness, name);
    hold_shift(&mut harness, true);
    drag_and_drop(&mut harness, from, &[vec2(5.0 * step / 4.0, 0.0)]);
    assert_eq!(length(&harness), 270);
    let from = right_edge(&harness, name);
    drag_and_drop(&mut harness, from, &[vec2(-20.0 * step, 0.0)]);
    assert_eq!(length(&harness), 1, "at least a tick");
    hold_shift(&mut harness, false);
}

#[test]
fn a_gate_hit_ends_at_the_pattern_end_where_that_cuts_a_step() {
    // A Hit off the Steps has 2540 ticks, 10 Steps and a part, to the end; one in the last
    // Step has 100.
    let device = SimulatedDevice::new();
    for (tick, name, room) in [(1300, "Hit A2 1.2.2", 2540), (3740, "Hit A2 1.4.4", 100)] {
        let mut short = hit(a(2), tick);
        short.length = Ticks(60);
        let mut harness = start(&device, project(vec![gate(2)], &[short]));
        let from = right_edge(&harness, name);
        drag_and_drop(&mut harness, from, &[vec2(600.0, 0.0)]);
        assert_eq!(hits(&harness), [(a(2), tick, 127, room)]);
    }

    // Four bars of 5/4 are the longest Pattern, 19 200 ticks, and the longest a Hit may be.
    let longest = Edit::SetTimeSignature {
        pattern: PATTERN,
        time_signature: TimeSignature::FiveFour,
    };
    let edits = vec![gate(2), set_bars(4), longest];
    let mut harness = start(&device, project(edits, &[hit(a(2), 0)]));
    let from = right_edge(&harness, "Hit A2 1.1.1");
    drag_and_drop(&mut harness, from, &[vec2(2000.0, 0.0)]);
    assert_eq!(hits(&harness), [(a(2), 0, 127, 19_200)]);
}

#[test]
fn the_right_edge_of_a_one_shot_hit_drags_its_velocity_and_not_its_length() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[hit(a(1), 960)]));
    let from = right_edge(&harness, "Hit A1 1.2.1");
    drag_and_drop(&mut harness, from, &[vec2(90.0, 0.0)]);
    assert_eq!(hits(&harness), [(a(1), 960, 127, 240)]);
    drag_and_drop(&mut harness, from, &[vec2(90.0, 27.0)]);
    assert_eq!(hits(&harness), [(a(1), 960, 100, 240)]);
}

#[test]
fn a_drag_that_changes_nothing_or_begins_on_an_empty_step_is_no_edit() {
    let device = SimulatedDevice::new();
    // Longer than what is left of the Pattern, as Overdub may record it.
    let mut long = hit(a(2), 3600);
    long.length = Ticks(960);
    let mut harness = start(&device, project(vec![gate(2)], &[long]));
    let before = pattern(&harness);
    let empty = step_at(&harness, "A2", 3, 16);
    drag_and_drop(&mut harness, empty, &[vec2(0.0, -40.0), vec2(80.0, 0.0)]);
    assert_eq!(pattern(&harness), before, "an empty Step");

    // Held on the edge for a second, which makes it a drag to egui.
    let edge = right_edge(&harness, "Hit A2 1.4.4");
    let at = drag(&mut harness, edge, &[]);
    for _ in 0..90 {
        harness.step();
    }
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(pattern(&harness), before, "held still");
    drag_and_drop(&mut harness, edge, &[vec2(40.0, 0.0), vec2(-40.0, 0.0)]);
    assert_eq!(pattern(&harness), before, "the edge back where it began");
    let body = harness.get_by_label("Hit A2 1.4.4").rect().left_center() + vec2(4.0, 0.0);
    drag_and_drop(&mut harness, body, &[vec2(0.0, 20.0), vec2(0.0, -20.0)]);
    assert_eq!(pattern(&harness), before, "back where it began");
}

#[test]
fn undo_during_a_drag_of_a_hit_ends_the_drag_and_keeps_the_redo_history() {
    let device = SimulatedDevice::new();
    // The same for the velocity in the Grid, in the lane, and for the length.
    for (name, by) in [
        ("Hit A2 1.1.1", vec2(0.0, 20.0)),
        ("Velocity A2 1.1.1", vec2(0.0, 20.0)),
        ("edge", vec2(90.0, 0.0)),
    ] {
        let mut harness = start(&device, project(vec![gate(2)], &[hit(a(2), 0)]));
        let body = harness.get_by_label("Hit A2 1.1.1").rect().center();
        drag_and_drop(&mut harness, body, &[vec2(0.0, 47.0)]);
        assert_eq!(hits(&harness), [(a(2), 0, 80, 240)]);

        let from = match name {
            "edge" => right_edge(&harness, "Hit A2 1.1.1"),
            name => harness.get_by_label(name).rect().center(),
        };
        let at = drag(&mut harness, from, &[by]);
        undo(&mut harness);
        assert_eq!(hits(&harness), [(a(2), 0, 127, 240)], "{name}: undone");
        assert_eq!(value_of(&harness, "Hit A2 1.1.1"), "velocity 127");
        move_to(&mut harness, at + by);
        button(&mut harness, at + by, false, Modifiers::NONE);
        assert_eq!(hits(&harness), [(a(2), 0, 127, 240)], "{name}: no edit");
        redo(&mut harness);
        assert_eq!(hits(&harness), [(a(2), 0, 80, 240)], "{name}: redo stays");
    }
}

#[test]
fn a_drag_stays_on_its_hit_while_keys_show_another_bank_or_the_pad_settings() {
    let device = SimulatedDevice::new();
    let b1 = pad(Bank::B, 1);
    for key in [Key::ArrowRight, Key::G] {
        let mut harness = start(&device, project(Vec::new(), &[hit(a(1), 0), hit(b1, 0)]));
        let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
        let at = drag(&mut harness, from, &[vec2(0.0, 27.0)]);
        press(&mut harness, key);
        button(&mut harness, at, false, Modifiers::NONE);
        assert_eq!(
            hits(&harness),
            [(a(1), 0, 100, 240), (b1, 0, 127, 240)],
            "{key:?}"
        );
        undo(&mut harness);
        assert_eq!(hits(&harness)[0].2, 127, "one edit");
    }
}

#[test]
fn m2_ac_11_m2_ac_12_a_velocity_dragged_while_the_pattern_plays_is_heard_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(Vec::new(), &[hit(a(1), 0)]));
    harness.key_press(Key::Space);
    harness.step();
    let mut played = play(&mut harness, &device, 100);
    let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
    // 64 down from 127 is 63. The drag goes on into the second pass, which still plays 127.
    let at = drag(&mut harness, from, &[vec2(0.0, 30.0), vec2(0.0, 34.0)]);
    played.extend(play(&mut harness, &device, 750));
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(hits(&harness), [(a(1), 0, 63, 240)]);
    played.extend(play(&mut harness, &device, 750));

    // The Chop holds 0.5: (63 / 127)² is 0.246078 of it.
    let peak = |pass: usize| {
        let pass = &played[pass * 96_000..][..1000];
        pass.iter().fold(0.0_f32, |peak, frame| peak.max(*frame))
    };
    for (pass, gain) in [(0, 1.0), (1, 1.0), (2, 0.246_078)] {
        let decibels = 20.0 * (peak(pass) / (0.5 * gain)).log10();
        assert!(decibels.abs() < 0.01, "pass {pass} is {decibels} dB off");
    }
}

#[test]
fn m2_ac_11_a_length_dragged_while_the_pattern_plays_is_heard_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let looping = Edit::SetPadSettings {
        pad: a(1),
        settings: PadSettings {
            trigger_mode: TriggerMode::Gate,
            looping: true,
            ..PadSettings::default()
        },
    };
    let mut harness = start(&device, project(vec![looping], &[hit(a(1), 0)]));
    harness.key_press(Key::Space);
    harness.step();
    let mut played = play(&mut harness, &device, 100);
    let step = 240.0 * per_tick(&harness, 3840.0);
    let from = right_edge(&harness, "Hit A1 1.1.1");
    drag_and_drop(&mut harness, from, &[vec2(3.0 * step, 0.0)]);
    assert_eq!(hits(&harness), [(a(1), 0, 127, 960)]);
    played.extend(play(&mut harness, &device, 1000));

    // One Step is 6000 frames, four are 24 000. The release that follows is far shorter than
    // the 6000 frames looked at here after each.
    let sounds = |from: usize| played[from..from + 100].iter().any(|frame| *frame != 0.0);
    assert!(sounds(5_800) && !sounds(12_000), "the first pass");
    let pass = 96_000;
    assert!(sounds(pass + 12_000) && sounds(pass + 23_800), "the next");
    assert!(!sounds(pass + 30_000), "the next ends after four Steps");
}

#[test]
fn the_velocity_lane_shows_the_selected_pad_and_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let all = [
        at_velocity(hit(a(1), 0), 100),
        at_velocity(hit(a(1), 960), 50),
        hit(a(2), 480),
    ];
    let mut harness = start(&device, project(Vec::new(), &all));
    let lane = "Velocity lane";
    assert_eq!(value_of(&harness, "Velocity A1 1.2.1"), "50");
    assert!(harness.query_by_label("Velocity A2 1.1.3").is_none());

    harness.get_by_label(lane).focus();
    harness.run();
    assert_eq!(value_of(&harness, lane), "A1 1.1.1, velocity 100");
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(value_of(&harness, lane), "A1 1.2.1, velocity 50");
    press(&mut harness, Key::ArrowUp);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    harness.run();
    assert_eq!(hits(&harness)[2], (a(1), 960, 59, 240));
    undo(&mut harness);
    assert_eq!(hits(&harness)[2].2, 60, "each press is one edit");

    // Space still plays the Pattern.
    press_once(&mut harness, Key::Space);
    play(&mut harness, &device, 2);
    harness.get_by_label("STOP, Space");
    press_once(&mut harness, Key::Space);
    play(&mut harness, &device, 2);
    harness.run();

    // ⌥-click resets to 100.
    let bar = harness.get_by_label("Velocity A1 1.2.1").rect().center();
    harness.event(Event::ModifiersChanged(Modifiers::ALT));
    move_to(&mut harness, bar);
    button(&mut harness, bar, true, Modifiers::ALT);
    button(&mut harness, bar, false, Modifiers::ALT);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    assert_eq!(hits(&harness)[2].2, 100);

    harness.get_by_label("Row A2").click();
    harness.run();
    assert_eq!(value_of(&harness, "Velocity A2 1.1.3"), "127");
    assert!(harness.query_by_label("Velocity A1 1.1.1").is_none());
    harness.get_by_label("Row A4").click();
    harness.run();
    assert_eq!(value_of(&harness, lane), "A4, no Hits");
}

fn press_once(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.step();
}

#[test]
fn the_grid_turns_no_page_while_a_hit_is_dragged() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, project(vec![set_bars(4)], &[hit(a(1), 0)]));
    choose(&mut harness, "Quantize", "1/32");
    harness.key_press(Key::Space);
    harness.step();
    let left = harness.get_by_label("Grid").rect().left();
    let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
    let at = drag(&mut harness, from, &[vec2(0.0, 27.0)]);
    // A bar and a half: the first page is 40 Steps of 1/32, a bar and a quarter.
    play(&mut harness, &device, 1125);
    assert_eq!(harness.get_by_label("Grid").rect().left(), left);
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(hits(&harness), [(a(1), 0, 100, 240)]);
    play(&mut harness, &device, 2);
    let turned = harness.get_by_label("Grid").rect().left();
    assert!(turned < left - 600.0, "then it turns to {turned}");
}

#[test]
fn the_grid_panel_stays_over_the_song_strip_and_shows_the_legend_where_it_fits() {
    let device = SimulatedDevice::new();
    let hits = [hit(a(1), 0)];
    let space = s4mpler_ui::tokens().space.s4;
    // The second Pattern is longer than the Grid is wide, which adds a scroll bar.
    for edits in [Vec::new(), vec![set_bars(4)]] {
        let mut harness = start(&device, project(edits, &hits));
        let room = |harness: &Harness<'static, App>| {
            // Over the strip's edge, 13 over its buttons, and the panel's own.
            harness.get_by_label("PLAY SONG").rect().top() - 13.0 - space
        };
        for text in [
            "CLICK STEP · ADD OR REMOVE HIT",
            "DRAG HIT ↕ · VELOCITY",
            "DRAG HIT'S RIGHT EDGE · LENGTH (GATE)",
            "⇧ · FINE",
            "CLICK ROW · SELECT PAD",
        ] {
            let rect = harness.get_by_label(text).rect();
            assert!(rect.bottom() + space < room(&harness), "{text}: {rect:?}");
            assert!(rect.right() < s4mpler_app::window_size().x - 2.0 * space);
        }

        harness.set_size(s4mpler_app::window_min_size());
        harness.run();
        assert!(harness.query_by_label("CLICK ROW · SELECT PAD").is_none());
        let lane = harness.get_by_label("Velocity lane").rect();
        assert!(lane.bottom() + space < room(&harness), "{lane:?}");
    }
}

#[test]
fn a_drag_of_a_length_keeps_a_velocity_set_with_the_keyboard_during_it() {
    let device = SimulatedDevice::new();
    let start_hit = at_velocity(hit(a(1), 0), 100);
    let mut harness = start(&device, project(vec![gate(1)], &[start_hit]));
    harness.get_by_label("Velocity lane").focus();
    harness.run();
    let step = 240.0 * per_tick(&harness, 3840.0);
    let from = right_edge(&harness, "Hit A1 1.1.1");
    let at = drag(&mut harness, from, &[vec2(2.0 * step, 0.0)]);
    press(&mut harness, Key::ArrowUp);
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(hits(&harness), [(a(1), 0, 110, 720)]);
}

#[test]
fn a_press_on_a_hit_drags_no_hit_of_a_bank_shown_before_the_pointer_moves() {
    let device = SimulatedDevice::new();
    let all = [hit(a(1), 0), hit(pad(Bank::B, 1), 0)];
    let mut harness = start(&device, project(Vec::new(), &all));
    let before = pattern(&harness);
    let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
    let at = drag(&mut harness, from, &[]);
    press(&mut harness, Key::ArrowRight);
    harness.get_by_label("Hit B1 1.1.1");
    move_to(&mut harness, at + vec2(0.0, 30.0));
    button(&mut harness, at + vec2(0.0, 30.0), false, Modifiers::NONE);
    assert_eq!(pattern(&harness), before);
}

#[test]
fn space_during_a_drag_neither_adds_nor_removes_a_hit_under_the_pointer() {
    let device = SimulatedDevice::new();
    let start_hit = at_velocity(hit(a(5), 0), 50);
    let mut harness = start(&device, project(Vec::new(), &[start_hit]));
    harness.get_by_label("Grid").focus();
    harness.run();
    let from = harness.get_by_label("Hit A5 1.1.1").rect().center();
    let at = drag(&mut harness, from, &[vec2(0.0, -50.0)]);
    press(&mut harness, Key::Space);
    button(&mut harness, at, false, Modifiers::NONE);
    assert_eq!(hits(&harness), [(a(5), 0, 100, 240)]);
}
