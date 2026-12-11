//! Seam 4 of ADR-0010: editing a Chop's boundaries in the Zoom, snapping to zero
//! crossings, zooming and scrolling, on a simulated audio device.

mod support;

use std::time::{Duration, Instant};

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Key, Modifiers, Pos2, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{SimulatedDevice, start_app_with_project};

const RATE: u64 = 48_000;
/// The Source lasts 1 s.
const SOURCE_FRAMES: u64 = RATE;
/// The Source is negative from here …
const FIRST_CROSSING: u64 = 17_000;
/// … to here, and positive elsewhere: its only two zero crossings.
const SECOND_CROSSING: u64 = 26_000;
/// The Chop on A1: 0.4 to 0.5 s, so the Zoom shows 0.3 to 0.6 s.
const CHOP: [u64; 2] = [19_200, 24_000];
const ZOOM: [u64; 2] = [14_400, 28_800];
/// 5 ms at 48 kHz.
const SNAP_FRAMES: u64 = 240;

fn a1() -> PadId {
    PadId::new(Bank::A, 1).expect("1 is a Pad number")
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

/// A Project with one 1 s stereo Source at 48 kHz and a Chop of it on A1.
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
                start: SourceFrames(CHOP[0]),
                end: SourceFrames(CHOP[1]),
            },
            selected: a1(),
            bank: Bank::A,
        })
        .expect("A1 is empty");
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

/// The app with [`project`], in the Chop View, once the peaks are built.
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

/// Drags the pointer from `from` to `to` with the primary button held, as a hand does,
/// one move per frame.
fn drag(harness: &mut Harness<'static, App>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for step in 1..=4 {
        harness.hover_at(from.lerp(to, step as f32 / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.run();
}

fn rect_of(harness: &Harness<'static, App>, label: &str) -> Rect {
    harness.get_by_label(label).rect()
}

/// The x of `frame` in the Zoom, which shows [`ZOOM`].
fn zoom_x(harness: &Harness<'static, App>, frame: u64) -> f32 {
    let zoom = rect_of(harness, "Zoom");
    zoom.left() + zoom.width() * (frame - ZOOM[0]) as f32 / (ZOOM[1] - ZOOM[0]) as f32
}

/// The frames one point of the Zoom spans.
fn zoom_point(harness: &Harness<'static, App>) -> u64 {
    ((ZOOM[1] - ZOOM[0]) as f32 / rect_of(harness, "Zoom").width()).ceil() as u64
}

/// Drags the tab named `tab` (`"Chop A1 end"`) to `frame` of the Zoom.
fn drag_tab(harness: &mut Harness<'static, App>, tab: &str, frame: u64) {
    let from = rect_of(harness, tab).center();
    let to = Pos2::new(zoom_x(harness, frame), from.y);
    drag(harness, from, to);
}

fn chop(harness: &Harness<'static, App>) -> Chop {
    harness
        .state()
        .project()
        .pad(a1())
        .chop
        .expect("A1 holds a Chop")
}

#[test]
fn m1_ac_08_a_dragged_end_moves_to_the_nearest_zero_crossing_within_5_ms() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    drag_tab(
        &mut harness,
        "Chop A1 end",
        SECOND_CROSSING - SNAP_FRAMES / 2,
    );

    let chop = chop(&harness);
    assert_eq!(
        [chop.start.0, chop.end.0],
        [CHOP[0], SECOND_CROSSING],
        "the end snaps to the crossing 2.5 ms after where it was dropped"
    );
}

/// Plays `key` once and returns the first buffer the device plays, then stops the Pad.
fn play(harness: &mut Harness<'static, App>, device: &SimulatedDevice, key: Key) -> Vec<[f32; 2]> {
    press(harness, key);
    let played = device.render_buffer();
    harness.key_press_modifiers(Modifiers::SHIFT, key);
    harness.run();
    for _ in 0..2 {
        device.render_buffer();
    }
    played
}

#[test]
fn m1_ac_08_a_dragged_start_moves_to_the_nearest_zero_crossing_and_the_pad_plays_from_it() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    drag_tab(
        &mut harness,
        "Chop A1 start",
        FIRST_CROSSING + SNAP_FRAMES * 3 / 4,
    );

    let chop = chop(&harness);
    assert_eq!(
        [chop.start.0, chop.end.0],
        [FIRST_CROSSING, CHOP[1]],
        "the start snaps to the crossing 3.75 ms before where it was dropped"
    );
    let played = play(&mut harness, &device, Key::Num1);
    let expected: Vec<f32> = (FIRST_CROSSING..FIRST_CROSSING + 4).map(sample).collect();
    let got: Vec<f32> = played[..4].iter().map(|frame| frame[0]).collect();
    assert_eq!(got, expected, "key 1 plays the Chop from its new start");
}

#[test]
fn m1_ac_08_a_boundary_with_no_zero_crossing_within_5_ms_stays_where_it_is_dropped() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    // The nearest crossing is 1 000 frames (20.8 ms) away.
    let dropped = SECOND_CROSSING - 1_000;

    drag_tab(&mut harness, "Chop A1 end", dropped);

    let end = chop(&harness).end.0;
    assert!(
        end.abs_diff(dropped) <= zoom_point(&harness),
        "the end stays where it was dropped, {dropped}: {end}"
    );
}

fn snap_is_on(harness: &Harness<'static, App>) -> bool {
    harness
        .get_by_role_and_label(Role::Button, "SNAP")
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

#[test]
fn m1_ac_08_with_snap_off_a_dragged_boundary_stays_where_it_is_dropped() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    assert!(snap_is_on(&harness), "Snap is on at first");
    harness.get_by_role_and_label(Role::Button, "SNAP").click();
    harness.run();
    assert!(!snap_is_on(&harness), "a click turns Snap off");
    let dropped = SECOND_CROSSING - SNAP_FRAMES / 2;

    drag_tab(&mut harness, "Chop A1 end", dropped);

    let end = chop(&harness).end.0;
    assert!(
        end != SECOND_CROSSING && end.abs_diff(dropped) <= zoom_point(&harness),
        "the end stays where it was dropped, {dropped}: {end}"
    );
}

#[test]
fn m1_ac_21_a_boundary_drag_is_one_undoable_command() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let before = chop(&harness);
    drag_tab(&mut harness, "Chop A1 end", SECOND_CROSSING);
    let after = chop(&harness);
    assert_ne!(after, before, "the drag moved the end");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(chop(&harness), before, "one ⌘Z takes the whole drag back");

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(chop(&harness), after, "⇧⌘Z moves the end again");
}

#[test]
fn m1_ac_21_undoing_a_boundary_drag_plays_the_chop_as_it_was() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    drag_tab(&mut harness, "Chop A1 start", FIRST_CROSSING);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();

    let played = play(&mut harness, &device, Key::Num1);
    assert_eq!(
        played[0][0],
        sample(CHOP[0]),
        "key 1 plays the Chop from its old start"
    );
}

#[test]
fn dragging_an_edge_tab_selects_no_range() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    drag_tab(&mut harness, "Chop A1 end", SECOND_CROSSING);

    assert!(
        harness
            .get_by_role_and_label(Role::Button, "MAKE CHOP, Return")
            .accesskit_node()
            .is_disabled(),
        "Make Chop stays disabled: the drag moved the edge, it selected no range"
    );
}

#[test]
fn m1_ac_08_a_range_made_into_a_chop_has_its_boundaries_snapped() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let y = rect_of(&harness, "Zoom").center().y;
    let from = Pos2::new(zoom_x(&harness, FIRST_CROSSING + SNAP_FRAMES / 2), y);
    let to = Pos2::new(zoom_x(&harness, SECOND_CROSSING - SNAP_FRAMES / 2), y);

    drag(&mut harness, from, to);
    press(&mut harness, Key::Enter);

    let a2 = PadId::new(Bank::A, 2).expect("2 is a Pad number");
    let chop = harness
        .state()
        .project()
        .pad(a2)
        .chop
        .expect("A2 holds the new Chop");
    assert_eq!(
        [chop.start.0, chop.end.0],
        [FIRST_CROSSING, SECOND_CROSSING]
    );
}

/// The start and end, in seconds, of what the Zoom shows, as its accessible value says.
fn zoom_shows(harness: &Harness<'static, App>) -> [f64; 2] {
    let value = harness
        .get_by_label("Zoom")
        .accesskit_node()
        .value()
        .expect("the Zoom tells what it shows")
        .to_owned();
    let seconds = |time: &str| {
        let (minutes, seconds) = time.split_once(':').expect("m:ss.mmm");
        minutes.parse::<f64>().expect("minutes") * 60.0 + seconds.parse::<f64>().expect("seconds")
    };
    let (start, end) = value.split_once(" to ").expect("<start> to <end>");
    [seconds(start), seconds(end)]
}

fn zoom_length(harness: &Harness<'static, App>) -> String {
    harness
        .get_by_role_and_label(Role::TextInput, "Zoom length")
        .accesskit_node()
        .value()
        .expect("the Zoom length shows a time")
        .to_owned()
}

#[test]
fn zoom_in_and_out_halve_and_double_what_the_zoom_shows_around_its_middle() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    assert_eq!(
        zoom_shows(&harness),
        [0.3, 0.6],
        "the Chop with its margins"
    );
    assert_eq!(zoom_length(&harness), "300 ms");

    harness.get_by_label("Zoom in").click();
    harness.run();
    assert_eq!(zoom_shows(&harness), [0.375, 0.525]);
    assert_eq!(zoom_length(&harness), "150 ms");

    for _ in 0..2 {
        harness.get_by_label("Zoom out").click();
        harness.run();
    }
    assert_eq!(zoom_shows(&harness), [0.15, 0.75]);
    assert_eq!(zoom_length(&harness), "600 ms");
}

#[test]
fn the_zoom_zooms_in_down_to_single_samples() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    for _ in 0..16 {
        harness.get_by_label("Zoom in").click();
        harness.run();
    }

    // 32 frames at 48 kHz.
    assert_eq!(zoom_length(&harness), "0.67 ms");
}

fn wheel(harness: &mut Harness<'static, App>, delta: f32, modifiers: Modifiers) {
    harness.hover_at(rect_of(harness, "Zoom").center());
    harness.step();
    harness.event(eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, delta),
        phase: eframe::egui::TouchPhase::Move,
        source: eframe::egui::MouseWheelSource::Unknown,
        modifiers,
    });
    harness.run();
}

#[test]
fn scrolling_over_the_zoom_pans_it_and_option_scrolling_zooms_it() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);

    wheel(&mut harness, -100.0, Modifiers::NONE);
    let [start, end] = zoom_shows(&harness);
    assert!(
        start > 0.3 && (end - start - 0.3).abs() < 0.002,
        "scrolling down shows later frames, as many as before: {start}–{end}"
    );

    wheel(&mut harness, 100.0, Modifiers::ALT);
    let [start, end] = zoom_shows(&harness);
    assert!(end - start < 0.29, "⌥-scrolling up zooms in: {start}–{end}");
}

#[test]
fn dragging_the_overview_zoom_frame_moves_the_zoom_and_selects_no_range() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let inner = rect_of(&harness, "Overview").shrink(s4mpler_ui::tokens().space.s1);
    let x = |seconds: f32| inner.left() + inner.width() * seconds;
    let y = inner.center().y;

    // The frame spans 0.3–0.6 s; drag its middle 0.2 s later.
    drag(&mut harness, Pos2::new(x(0.45), y), Pos2::new(x(0.65), y));

    let [start, end] = zoom_shows(&harness);
    assert!(
        (start - 0.5).abs() < 0.005 && (end - 0.8).abs() < 0.005,
        "the Zoom shows 0.5–0.8 s: {start}–{end}"
    );
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "MAKE CHOP, Return")
            .accesskit_node()
            .is_disabled(),
        "moving the frame selects no range"
    );
}
