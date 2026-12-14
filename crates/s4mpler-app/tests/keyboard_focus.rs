//! Seam 4 of ADR-0010: the view keys ⌘1 and ⌘2, and keyboard focus moving through the
//! controls with Tab, on a simulated audio device (#46).

mod support;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Event, Key, Modifiers, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::App;
use s4mpler_project::{Bank, FilterType, PadId, PadSettings, SourceFrames, TriggerMode, VoiceMode};
use support::{
    SimulatedDevice, show_chop_view, show_pad_settings, start_app_with_test_sound,
    start_app_with_test_sound_on,
};

/// More presses of Tab than either view has controls.
const MAX_STOPS: usize = 120;

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn press_command(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press_modifiers(Modifiers::COMMAND, key);
    harness.run();
}

fn shows_chop_view(harness: &Harness<'static, App>) -> bool {
    harness.query_by_label("Overview").is_some()
}

/// The role and accessible name of the control with keyboard focus.
fn focused(harness: &Harness<'static, App>) -> Option<(Role, String)> {
    harness.ctx.memory(|memory| memory.focused())?;
    let node = harness
        .query_all_by(|node| node.is_focused())
        .last()
        .expect("the focused control is in the accessibility tree");
    let node = node.accesskit_node();
    Some((node.role(), node.label().unwrap_or_default()))
}

fn control(role: Role, name: &str) -> Option<(Role, String)> {
    Some((role, name.to_owned()))
}

/// Presses Tab until the control of `role` named `name` has keyboard focus.
fn tab_to(harness: &mut Harness<'static, App>, role: Role, name: &str) {
    for _ in 0..MAX_STOPS {
        if focused(harness) == control(role, name) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab reaches {role:?} {name}");
}

/// Every control keyboard focus stops at, from none back to none with `modifiers` and Tab.
fn stops(harness: &mut Harness<'static, App>, modifiers: Modifiers) -> Vec<(Role, String)> {
    press(harness, Key::Escape);
    let mut stops = Vec::new();
    for _ in 0..MAX_STOPS {
        harness.key_press_modifiers(modifiers, Key::Tab);
        harness.run();
        let Some(stop) = focused(harness) else { break };
        if stops.first() == Some(&stop) {
            break;
        }
        stops.push(stop);
    }
    stops
}

/// Types `text` into the text field with keyboard focus.
fn type_text(harness: &mut Harness<'static, App>, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run();
}

fn a1() -> PadId {
    PadId::new(Bank::A, 1).expect("1 is a Pad number")
}

fn a1_settings(harness: &Harness<'static, App>) -> PadSettings {
    harness.state().project().pad(a1()).settings
}

/// Whether the next buffers `device` plays sound.
fn sounds(device: &SimulatedDevice) -> bool {
    (0..4).any(|_| {
        device
            .render_buffer()
            .iter()
            .any(|frame| *frame != [0.0; 2])
    })
}

/// Lets what sounds end: the test sound lasts 250 ms.
fn play_out(device: &SimulatedDevice) {
    for _ in 0..200 {
        device.render_buffer();
    }
}

#[test]
fn command_1_and_2_show_the_play_view_and_the_chop_view_from_either() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);

    press_command(&mut harness, Key::Num2);
    assert!(shows_chop_view(&harness), "⌘2 shows the Chop View");
    press_command(&mut harness, Key::Num2);
    assert!(shows_chop_view(&harness), "⌘2 keeps the Chop View");
    press_command(&mut harness, Key::Num1);
    assert!(!shows_chop_view(&harness), "⌘1 shows the Play View");
    press_command(&mut harness, Key::Num1);
    assert!(!shows_chop_view(&harness), "⌘1 keeps the Play View");
    assert!(
        device
            .render_buffer()
            .iter()
            .all(|frame| *frame == [0.0; 2]),
        "⌘1 plays no Pad"
    );
}

#[test]
fn command_2_shows_the_chop_view_while_a_text_field_has_focus() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_pad_settings(&mut harness);
    tab_to(&mut harness, Role::TextInput, "VOLUME");
    press(&mut harness, Key::Enter);
    assert!(harness.ctx.text_edit_focused(), "the Readout is typed into");

    press_command(&mut harness, Key::Num2);

    assert!(shows_chop_view(&harness));
    assert!(!harness.ctx.text_edit_focused());
}

#[test]
fn tab_moves_focus_and_keeps_the_view() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);

    press(&mut harness, Key::Tab);

    assert!(!shows_chop_view(&harness), "Tab doesn't switch views");
    assert_eq!(focused(&harness), control(Role::RadioButton, "PLAY"));
}

#[test]
fn the_toolbar_and_the_shortcut_bar_name_the_view_keys() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    for _ in 0..2 {
        harness.get_by_label("⌘1");
        harness.get_by_label("⌘2");
        harness.get_by_label("⌘1 ⌘2 VIEW");
        assert!(harness.query_by_label("Tab").is_none());
        press_command(&mut harness, Key::Num2);
    }
}

#[test]
fn tab_reaches_every_control_of_the_play_view_in_both_directions() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);

    let grid = stops(&mut harness, Modifiers::NONE);
    let mut grid_backwards = stops(&mut harness, Modifiers::SHIFT);
    show_pad_settings(&mut harness);
    let forwards = stops(&mut harness, Modifiers::NONE);
    let mut backwards = stops(&mut harness, Modifiers::SHIFT);

    let mut expected = vec![
        (Role::RadioButton, "PLAY".to_owned()),
        (Role::Button, "PLAY, Space".to_owned()),
        (Role::Button, "OVERDUB, Return".to_owned()),
        (Role::TextInput, "Tempo".to_owned()),
        (Role::Button, "METRONOME, M".to_owned()),
        (Role::TextInput, "Metronome volume".to_owned()),
        (Role::RadioButton, "1/16".to_owned()),
        (
            Role::ListItem,
            "Pattern 01, Pattern 1, 1 BAR · 4/4".to_owned(),
        ),
        (Role::Button, "NEW".to_owned()),
        (Role::Button, "DUPLICATE".to_owned()),
        (Role::Button, "RENAME".to_owned()),
        (Role::Button, "DELETE".to_owned()),
        (Role::RadioButton, "A".to_owned()),
    ];
    let keys = [
        "1", "2", "3", "4", "Q", "W", "E", "R", "A", "S", "D", "F", "Z", "X", "C", "V",
    ];
    for (index, key) in keys.into_iter().enumerate() {
        let chop = if index == 0 { ", Chop 250 ms" } else { "" };
        let name = format!("Pad A{}, key {key}{chop}", index + 1);
        expected.push((Role::Button, name));
    }
    let mut expected_grid = expected.clone();
    for (role, name) in [
        (Role::RadioButton, "GRID"),
        (Role::RadioButton, "1"),
        (Role::RadioButton, "4/4"),
        (Role::TextInput, "Swing"),
        (Role::RadioButton, "1/16"),
        (Role::Grid, "Grid"),
        (Role::Button, "PLAY SONG"),
        (Role::Button, "ADD P01"),
    ] {
        expected_grid.push((role, name.to_owned()));
    }
    assert_eq!(grid, expected_grid);
    grid_backwards.reverse();
    assert_eq!(grid_backwards, expected_grid);
    expected.push((Role::RadioButton, "PAD SETTINGS".to_owned()));
    for name in [
        "VOLUME",
        "PAN",
        "TUNE",
        "FINE",
        "ATTACK",
        "RELEASE",
        "CUTOFF",
        "RESONANCE",
    ] {
        expected.push((Role::Slider, name.to_owned()));
        expected.push((Role::TextInput, name.to_owned()));
    }
    for (role, name) in [
        (Role::RadioButton, "OFF"),
        (Role::RadioButton, "ONE-SHOT"),
        (Role::RadioButton, "MONO"),
        (Role::Button, "LOOP"),
        (Role::Button, "REVERSE"),
        (Role::RadioButton, "NONE"),
        (Role::Button, "PLAY SONG"),
        (Role::Button, "ADD P01"),
    ] {
        expected.push((role, name.to_owned()));
    }
    assert_eq!(forwards, expected);
    backwards.reverse();
    assert_eq!(backwards, expected);
}

#[test]
fn every_pad_setting_changes_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_pad_settings(&mut harness);

    for (name, key) in [
        ("VOLUME", Key::ArrowRight),
        ("PAN", Key::ArrowRight),
        ("TUNE", Key::ArrowRight),
        ("FINE", Key::ArrowLeft),
        ("ATTACK", Key::ArrowRight),
        ("RELEASE", Key::ArrowUp),
        ("CUTOFF", Key::ArrowLeft),
        ("RESONANCE", Key::ArrowRight),
    ] {
        tab_to(&mut harness, Role::Slider, name);
        press(&mut harness, key);
        assert_eq!(
            focused(&harness),
            control(Role::Slider, name),
            "an arrow keeps focus on the Fader"
        );
    }
    let settings = a1_settings(&harness);
    assert_eq!(settings.volume.decibels(), 0.5);
    assert_eq!(settings.pan.get(), 1);
    assert_eq!(settings.semitones.get(), 1);
    assert_eq!(settings.cents.get(), -1);
    assert_eq!(settings.attack.get(), 0.01);
    assert_eq!(settings.release.get(), 0.01);
    assert!(settings.filter.cutoff.get() < 20_000.0);
    assert_eq!(settings.filter.resonance.get(), 1.0);

    for (name, text) in [
        ("VOLUME", "-6"),
        ("PAN", "L40"),
        ("TUNE", "12"),
        ("FINE", "25"),
        ("ATTACK", "200 ms"),
        ("RELEASE", "2 s"),
        ("CUTOFF", "3.5k"),
        ("RESONANCE", "20"),
    ] {
        tab_to(&mut harness, Role::TextInput, name);
        press(&mut harness, Key::Enter);
        assert!(harness.ctx.text_edit_focused(), "Return types into {name}");
        type_text(&mut harness, text);
        press(&mut harness, Key::Enter);
        assert!(!harness.ctx.text_edit_focused(), "Return confirms {name}");
        assert_eq!(
            focused(&harness),
            control(Role::TextInput, name),
            "focus comes back to the Readout"
        );
    }
    let settings = a1_settings(&harness);
    assert_eq!(settings.volume.decibels(), -6.0);
    assert_eq!(settings.pan.get(), -40);
    assert_eq!(settings.semitones.get(), 12);
    assert_eq!(settings.cents.get(), 25);
    assert_eq!(settings.attack.get(), 0.2);
    assert_eq!(settings.release.get(), 2.0);
    assert_eq!(settings.filter.cutoff.get(), 3500.0);
    assert_eq!(settings.filter.resonance.get(), 20.0);

    for (from, to) in [
        ("OFF", "LOW-PASS"),
        ("ONE-SHOT", "GATE"),
        ("MONO", "POLY"),
        ("NONE", "1"),
    ] {
        tab_to(&mut harness, Role::RadioButton, from);
        press(&mut harness, Key::ArrowRight);
        assert_eq!(
            focused(&harness),
            control(Role::RadioButton, to),
            "focus follows the choice"
        );
    }
    tab_to(&mut harness, Role::Button, "LOOP");
    press(&mut harness, Key::Space);
    tab_to(&mut harness, Role::Button, "REVERSE");
    press(&mut harness, Key::Enter);
    let settings = a1_settings(&harness);
    assert_eq!(settings.filter.filter_type, FilterType::LowPass);
    assert_eq!(settings.trigger_mode, TriggerMode::Gate);
    assert_eq!(settings.voice_mode, VoiceMode::Poly);
    assert_eq!(settings.choke_group.get(), 1);
    assert!(settings.looping && settings.reverse);
}

/// Space presses a Readout too, and its own space is not typed.
#[test]
fn space_types_into_a_readout_without_a_space() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_pad_settings(&mut harness);
    tab_to(&mut harness, Role::TextInput, "PAN");

    harness.key_press(Key::Space);
    harness.event(Event::Text(" ".to_owned()));
    harness.run();

    assert!(harness.ctx.text_edit_focused());
    press(&mut harness, Key::Enter);
    assert_eq!(a1_settings(&harness).pan.get(), 0, "still C");
    assert_eq!(focused(&harness), control(Role::TextInput, "PAN"));
}

#[test]
fn tab_reaches_every_control_of_the_chop_view_in_both_directions() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_chop_view(&mut harness);

    let forwards = stops(&mut harness, Modifiers::NONE);
    let mut backwards = stops(&mut harness, Modifiers::SHIFT);
    backwards.reverse();

    assert_eq!(backwards, forwards);
    for (role, name) in [
        (Role::RadioButton, "CHOP"),
        (Role::Button, "SNAP"),
        (Role::Button, "Play, Space"),
        (
            Role::ListItem,
            "test sound.wav, 0:00 · 48 kHz · stereo · 1 Chop",
        ),
        (Role::Button, "Pad A1, key 1, Chop 250 ms"),
        (Role::Button, "Pad A16, key V"),
        (Role::Button, "PLAY CHOP"),
        (Role::Button, "MOVE TO PAD…"),
        (Role::Button, "DELETE CHOP"),
        (Role::Button, "Chop A1, 250 ms"),
        (Role::Image, "Overview"),
        (Role::Button, "Zoom in"),
        (Role::Button, "Zoom out"),
        (Role::Image, "Zoom"),
        (Role::Button, "Chop A1 start"),
        (Role::Button, "Chop A1 end"),
    ] {
        assert!(
            forwards.contains(&(role, name.to_owned())),
            "{role:?} {name} in {forwards:?}"
        );
    }
    // The Readouts here only show a value.
    assert!(forwards.iter().all(|(role, _)| *role != Role::TextInput));
}

#[test]
fn the_chop_view_toolbar_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_chop_view(&mut harness);

    tab_to(&mut harness, Role::Button, "SNAP");
    press(&mut harness, Key::Space);
    assert_ne!(
        harness
            .get_by_role_and_label(Role::Button, "SNAP")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True),
        "Space turns Snap off"
    );
    assert!(!sounds(&device), "Space doesn't play the Source");

    // The playhead redraws the window for as long as the Source plays, so frame by frame.
    tab_to(&mut harness, Role::Button, "Play, Space");
    harness.key_press(Key::Space);
    harness.step();
    harness.step();
    assert!(sounds(&device), "Space on Play plays the Source, once");
    harness.step();
    for _ in 0..MAX_STOPS {
        if focused(&harness) == control(Role::Button, "TAP CHOP, T") {
            break;
        }
        harness.key_press(Key::Tab);
        harness.step();
        harness.step();
    }
    let chops = |harness: &Harness<'static, App>| {
        PadId::all()
            .filter(|&pad| harness.state().project().pad(pad).chop.is_some())
            .count()
    };
    assert_eq!(chops(&harness), 1);
    harness.key_press(Key::Enter);
    harness.step();
    harness.step();
    play_out(&device);
    harness.run();
    assert_eq!(chops(&harness), 2, "Return on Tap Chop taps");

    tab_to(&mut harness, Role::RadioButton, "CHOP");
    press(&mut harness, Key::ArrowRight);
    assert!(!shows_chop_view(&harness), "→ on the view tabs");
    assert_eq!(focused(&harness), control(Role::RadioButton, "PLAY"));
}

#[test]
fn the_selected_chop_panel_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_chop_view(&mut harness);

    tab_to(&mut harness, Role::Button, "PLAY CHOP");
    press(&mut harness, Key::Space);
    assert!(sounds(&device), "Space on Play Chop plays it");
    play_out(&device);

    tab_to(&mut harness, Role::Button, "MOVE TO PAD…");
    press(&mut harness, Key::Enter);
    tab_to(&mut harness, Role::RadioButton, "A");
    press(&mut harness, Key::ArrowRight);
    tab_to(&mut harness, Role::Button, "B3");
    press(&mut harness, Key::Enter);
    let b3 = PadId::new(Bank::B, 3).expect("3 is a Pad number");
    assert!(harness.state().project().pad(b3).chop.is_some());
    assert!(harness.state().project().pad(a1()).chop.is_none());
    assert!(
        harness.query_by_label("B4").is_none(),
        "the list of Pads closes"
    );
    assert_eq!(
        focused(&harness),
        control(Role::Button, "MOVE TO PAD…"),
        "focus comes back to the button"
    );

    tab_to(&mut harness, Role::Button, "DELETE CHOP");
    press(&mut harness, Key::Space);
    assert!(harness.state().project().pad(b3).chop.is_none());
}

#[test]
fn settings_work_with_the_keyboard_alone() {
    let speakers = SimulatedDevice::named("Speakers", 44_100..=48_000, 64..=512);
    let headphones = SimulatedDevice::named("Headphones", 44_100..=48_000, 64..=512);
    let host = SimulatedDevice::host_of(&[speakers.clone(), headphones.clone()]);
    let mut harness = start_app_with_test_sound_on(host, None);
    press_command(&mut harness, Key::Comma);
    let device = |harness: &Harness<'static, App>| {
        harness
            .get_by_role_and_label(Role::ComboBox, "Output device")
            .accesskit_node()
            .value()
    };

    tab_to(&mut harness, Role::ComboBox, "Output device");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(device(&harness).as_deref(), Some("Headphones"));
    assert_eq!(
        focused(&harness),
        control(Role::ComboBox, "Output device"),
        "an arrow keeps focus on the Select"
    );
    press(&mut harness, Key::Space);
    tab_to(&mut harness, Role::ListBoxOption, "Speakers");
    press(&mut harness, Key::Enter);
    assert_eq!(device(&harness).as_deref(), Some("Speakers"));
    assert!(speakers.is_playing());
    assert!(
        harness
            .query_by_role_and_label(Role::ListBoxOption, "Speakers")
            .is_none(),
        "the list closes"
    );
    assert_eq!(focused(&harness), control(Role::ComboBox, "Output device"));

    tab_to(&mut harness, Role::RadioButton, "48 kHz");
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(focused(&harness), control(Role::RadioButton, "44.1 kHz"));
    tab_to(&mut harness, Role::RadioButton, "128");
    press(&mut harness, Key::ArrowRight);
    harness.get_by_label("Speakers · 44.1 kHz · 256");

    tab_to(&mut harness, Role::Button, "Close window");
    press(&mut harness, Key::Space);
    assert!(
        harness
            .query_by_role_and_label(Role::ComboBox, "Output device")
            .is_none(),
        "Settings closes"
    );
}

#[test]
fn pad_keys_play_while_a_control_has_focus_and_esc_gives_the_other_keys_back() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_chop_view(&mut harness);
    tab_to(&mut harness, Role::Button, "SNAP");

    press(&mut harness, Key::Num1);
    assert!(sounds(&device), "1 plays Pad A1");
    play_out(&device);
    press(&mut harness, Key::ArrowRight);
    harness.get_by_label("Pad A1, key 1, Chop 250 ms");

    press(&mut harness, Key::Escape);
    assert_eq!(focused(&harness), None, "Esc takes focus away");
    press(&mut harness, Key::ArrowRight);
    harness.get_by_label("Pad B1, key 1");
    harness.key_press(Key::Space);
    harness.step();
    harness.step();
    assert!(sounds(&device), "Space plays the Source");
}

/// Return on a focused control presses it and makes no Chop of the selected range.
#[test]
fn return_on_a_focused_control_does_not_make_a_chop() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_chop_view(&mut harness);
    let overview = harness.get_by_label("Overview").rect();
    harness.drag_at(overview.center());
    harness.step();
    harness.hover_at(overview.center() + vec2(100.0, 0.0));
    harness.step();
    harness.drop_at(overview.center() + vec2(100.0, 0.0));
    harness.run();
    let before = harness.state().project().clone();

    tab_to(&mut harness, Role::Button, "SNAP");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().project(), &before);

    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Enter);
    let a2 = PadId::new(Bank::A, 2).expect("2 is a Pad number");
    let chop = harness.state().project().pad(a2).chop;
    assert!(
        chop.is_some_and(|chop| chop.end > chop.start && chop.start > SourceFrames(0)),
        "Return makes the Chop again: {chop:?}"
    );
}

/// The waveform views use neither Space nor Return themselves, so there the two keys keep
/// playing the Source from the playhead and making Chops.
#[test]
fn space_and_return_keep_their_actions_on_the_waveform_views() {
    // The Chop made is selected, so its edge tabs replace those of A1.
    for (role, name, then) in [
        (Role::Image, "Overview", "Overview"),
        (Role::Image, "Zoom", "Zoom"),
        (Role::Button, "Chop A1 start", "Chop A2 start"),
    ] {
        let device = SimulatedDevice::new();
        let mut harness = start_app_with_test_sound(&device);
        show_chop_view(&mut harness);
        let zoom = harness.get_by_label("Zoom").rect();
        harness.drag_at(zoom.center());
        harness.step();
        harness.hover_at(zoom.center() + vec2(100.0, 0.0));
        harness.step();
        harness.drop_at(zoom.center() + vec2(100.0, 0.0));
        harness.run();

        tab_to(&mut harness, role, name);
        press(&mut harness, Key::Enter);
        let a2 = PadId::new(Bank::A, 2).expect("2 is a Pad number");
        assert!(
            harness.state().project().pad(a2).chop.is_some(),
            "Return makes the Chop on {name}"
        );

        let time = |harness: &Harness<'static, App>| {
            harness
                .get_by_role_and_label(Role::TextInput, "Playhead")
                .accesskit_node()
                .value()
        };
        assert_eq!(time(&harness).as_deref(), Some("0:00.000"), "on {name}");
        tab_to(&mut harness, role, then);
        harness.key_press(Key::Space);
        harness.step();
        harness.step();
        assert!(sounds(&device), "Space plays the Source on {name}");
    }
}

/// Fails unless each stop of Tab that shares a row with the one before it is to its right.
fn assert_rows_run_left_to_right(harness: &mut Harness<'static, App>) {
    press(harness, Key::Escape);
    let mut before: Option<(String, Rect)> = None;
    let count = stops(harness, Modifiers::NONE).len();
    press(harness, Key::Escape);
    for _ in 0..count {
        press(harness, Key::Tab);
        let (_, name) = focused(harness).expect("a control has focus");
        let rect = harness
            .query_all_by(|node| node.is_focused())
            .last()
            .expect("the focused control is in the accessibility tree")
            .rect();
        if let Some((last, at)) = &before
            && at.y_range().contains(rect.center().y)
            && rect.y_range().contains(at.center().y)
        {
            assert!(
                rect.left() > at.left(),
                "{name} at {rect:?} follows {last} at {at:?}"
            );
        }
        before = Some((name, rect));
    }
}

#[test]
fn tab_runs_left_to_right_in_every_row() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    assert_rows_run_left_to_right(&mut harness);
    show_pad_settings(&mut harness);
    assert_rows_run_left_to_right(&mut harness);

    show_chop_view(&mut harness);
    // A selected range enables Make Chop.
    let zoom = harness.get_by_label("Zoom").rect();
    harness.drag_at(zoom.center());
    harness.step();
    harness.hover_at(zoom.center() + vec2(100.0, 0.0));
    harness.step();
    harness.drop_at(zoom.center() + vec2(100.0, 0.0));
    harness.run();
    assert_rows_run_left_to_right(&mut harness);
    let names: Vec<String> = stops(&mut harness, Modifiers::NONE)
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    for row in [
        ["CHOP", "Play, Space", "SNAP"],
        ["MAKE CHOP, Return", "Zoom out", "Zoom in"],
    ] {
        assert!(
            names.windows(3).any(|names| names == row),
            "{row:?} in {names:?}"
        );
    }

    press_command(&mut harness, Key::Comma);
    assert_rows_run_left_to_right(&mut harness);
}

/// Types `text` into the Readout named `name` over its value, without confirming it.
fn type_over(harness: &mut Harness<'static, App>, name: &str, text: &str) {
    tab_to(harness, Role::TextInput, name);
    press(harness, Key::Enter);
    type_text(harness, text);
}

#[test]
fn tab_in_a_readout_confirms_the_value_and_moves_focus() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_pad_settings(&mut harness);

    type_over(&mut harness, "VOLUME", "-6");
    press(&mut harness, Key::Tab);
    assert_eq!(a1_settings(&harness).volume.decibels(), -6.0);
    assert_eq!(focused(&harness), control(Role::Slider, "PAN"));

    type_over(&mut harness, "PAN", "L40");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    harness.run();
    assert_eq!(a1_settings(&harness).pan.get(), -40);
    assert_eq!(
        focused(&harness),
        control(Role::Slider, "PAN"),
        "⇧Tab moves to the control before the Readout"
    );
    assert!(!harness.ctx.text_edit_focused());

    press_command(&mut harness, Key::Z);
    assert_eq!(a1_settings(&harness).pan.get(), 0, "one undoable edit");
    assert_eq!(a1_settings(&harness).volume.decibels(), -6.0);
}

#[test]
fn tab_in_a_readout_keeps_text_that_is_no_value_as_return_does() {
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_test_sound(&device);
    show_pad_settings(&mut harness);
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        type_over(&mut harness, "CUTOFF", "3.5q");
        harness.key_press_modifiers(modifiers, Key::Tab);
        harness.run();
        assert!(harness.ctx.text_edit_focused(), "still typing");
        assert_eq!(a1_settings(&harness), PadSettings::default());
        press(&mut harness, Key::Escape);
        assert_eq!(a1_settings(&harness), PadSettings::default());
    }
}
