//! Seam 4 of ADR-0010: the Chop View showing a Source and making Chops, on a simulated
//! audio device.
//!
//! The tests open a Project whose Chops they generate, then make more through the view.

mod support;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Color32, Event, Key, Modifiers, Pos2, Rect, epaint::Primitive};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, Pad, PadId, Project, Source,
    SourceFrames, SourceId,
};
use support::{
    BUFFER_FRAMES, SimulatedDevice, at_full_velocity, show_chop_view, show_play_view,
    start_app_with_project, start_app_with_project_rendered,
};

const RATE: u64 = 48_000;
/// The shown Source lasts 6 s.
const SOURCE_FRAMES: u64 = 6 * RATE;
/// The Chop swaps the engine's queue takes while the device renders nothing:
/// `CHOP_QUEUE_CAPACITY` in `src/audio.rs`.
const CHOP_QUEUE_CAPACITY: usize = 128;

const INSTRUMENT: &str = include_str!("../../../design/kits/instrument/kit.json");

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("test Pads are 1 to 16")
}

/// Frame `frame` of the shown Source: a ramp from 0 to 1 on the left and its negative
/// on the right, so every frame played tells where it came from.
fn ramp(frame: u64) -> [f32; 2] {
    let level = frame as f32 / SOURCE_FRAMES as f32;
    [level, -level]
}

/// A Project with two stereo Sources at 48 kHz. The first, `ramp.wav`, lasts 6 s and
/// holds Chops on A1 (0–1 s), A2 (0.5–1.5 s, overlapping A1) and A5 (3–4 s). The
/// second, `other.wav`, lasts 1 s and holds a Chop on A3.
fn project() -> (Project, SourceAudio) {
    let mut project = OpenProject::new(Project::new());
    let mut sources = SourceAudio::new();
    for (id, name, frames) in [(0, "ramp.wav", SOURCE_FRAMES), (1, "other.wav", RATE)] {
        project
            .apply(Edit::AddSource(Source {
                id: SourceId(id),
                file_name: name.to_owned(),
                content_hash: ContentHash(name.to_owned()),
                sample_rate: RATE as u32,
                channels: Channels::Stereo,
                length: SourceFrames(frames),
            }))
            .expect("the Source is new");
        let audio = (0..frames).map(ramp).collect();
        sources.insert(
            SourceId(id),
            StereoBuffer::new(SampleRate::from_hz(RATE as u32), audio),
        );
    }
    let seconds = |s: f64| SourceFrames((s * RATE as f64) as u64);
    for (number, source, start, end) in [
        (1, 0, 0.0, 1.0),
        (2, 0, 0.5, 1.5),
        (5, 0, 3.0, 4.0),
        (3, 1, 0.0, 0.5),
    ] {
        let pad = pad(Bank::A, number);
        project
            .apply(Edit::CreateChop {
                chop: Chop {
                    source: SourceId(source),
                    start: seconds(start),
                    end: seconds(end),
                },
                selected: pad,
                bank: Bank::A,
            })
            .expect("the Pad is empty");
    }
    (project.project().clone(), sources)
}

/// The app with [`project`], in the Chop View, once the peaks of every Source are built.
fn chop_view(device: &SimulatedDevice) -> Harness<'static, App> {
    let (project, sources) = project();
    let mut harness = start_app_with_project(device, project, sources);
    show_chop_view(&mut harness);
    harness
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

/// `pad-NN` (bright) or `pad-NN-dim` of the Instrument Kit for Pad position `number`,
/// read from the Kit file's text rather than through the Kit loader.
fn pad_tone(number: u8, dim: bool) -> Color32 {
    let json: serde_json::Value = serde_json::from_str(INSTRUMENT).expect("valid JSON");
    let tone = if dim { "dim" } else { "bright" };
    hex(&json["padPalette"][tone][usize::from(number - 1)])
}

/// The Display's waveform colour of the Instrument Kit, read from the Kit file's text.
fn wave_idle() -> Color32 {
    let json: serde_json::Value = serde_json::from_str(INSTRUMENT).expect("valid JSON");
    hex(&json["display"]["wave"])
}

fn hex(value: &serde_json::Value) -> Color32 {
    let hex = value.as_str().expect("a colour");
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex colour");
    Color32::from_rgb(channel(1), channel(3), channel(5))
}

/// Every opaque vertex the last frame painted, with its colour. Tessellating needs no
/// GPU, so this runs where wgpu has no adapter.
fn painted(harness: &Harness<'static, App>) -> Vec<(Pos2, Color32)> {
    let output = harness.output().clone();
    harness
        .ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .filter_map(|clipped| match clipped.primitive {
            Primitive::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .flat_map(|mesh| mesh.vertices)
        .filter(|vertex| vertex.color.a() == u8::MAX)
        .map(|vertex| (vertex.pos, vertex.color))
        .collect()
}

/// The left and right of the vertices painted in `color` inside `rect`, and their top.
fn extent(painted: &[(Pos2, Color32)], rect: Rect, color: Color32) -> Option<(f32, f32, f32)> {
    painted
        .iter()
        .filter(|(pos, c)| *c == color && rect.expand(0.5).contains(*pos))
        .fold(None, |extent, (pos, _)| {
            let (left, right, top) = extent.unwrap_or((pos.x, pos.x, pos.y));
            Some((left.min(pos.x), right.max(pos.x), top.min(pos.y)))
        })
}

fn rect_of(harness: &Harness<'static, App>, label: &str) -> Rect {
    harness.get_by_label(label).rect()
}

fn is_toggled(harness: &Harness<'static, App>, label: &str) -> bool {
    harness.get_by_label(label).accesskit_node().toggled() == Some(Toggled::True)
}

/// Whether the view switch shows `view` (`CHOP` or `PLAY`) as on.
fn shows_view(harness: &Harness<'static, App>, view: &str) -> bool {
    harness
        .get_by_role_and_label(Role::RadioButton, view)
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

/// The playhead's time as the toolbar shows it.
fn playhead(harness: &Harness<'static, App>) -> String {
    harness
        .get_by_label("Playhead")
        .accesskit_node()
        .value()
        .expect("the playhead shows a time")
        .to_owned()
}

/// The Overview's inner rect: its well less the `space-1` padding the waveform keeps.
fn overview_inner(harness: &Harness<'static, App>) -> Rect {
    rect_of(harness, "Overview").shrink(s4mpler_ui::tokens().space.s1)
}

#[test]
fn command_1_and_2_switch_between_the_play_view_and_the_chop_view() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project(&device, project, sources);
    assert!(
        shows_view(&harness, "PLAY"),
        "the app opens in the Play View"
    );
    assert!(harness.query_by_label("Overview").is_none());
    assert!(harness.query_by_label("SOURCES").is_none());

    show_chop_view(&mut harness);
    assert!(shows_view(&harness, "CHOP"), "⌘2 shows the Chop View");
    harness.get_by_label("Overview");
    harness.get_by_label("Zoom");
    harness.get_by_label("SOURCES");
    harness.get_by_label("Pad A1, key 1, Chop 1.00 s");

    show_play_view(&mut harness);
    assert!(shows_view(&harness, "PLAY"), "⌘1 shows the Play View again");
    assert!(harness.query_by_label("Overview").is_none());
}

#[test]
fn m1_ac_05_the_overview_draws_the_whole_source_and_a_marker_per_chop() {
    let device = SimulatedDevice::new();
    let harness = chop_view(&device);
    let inner = overview_inner(&harness);
    let painted = painted(&harness);

    let (left, right, _) = extent(&painted, inner, wave_idle()).expect("the waveform is drawn");
    assert!(
        left <= inner.left() + 1.0 && right >= inner.right() - 1.0,
        "the waveform spans the whole Overview {inner:?}: {left}..{right}"
    );
    // Pad A1 is selected, so its Chop is: bright. The others are dim (M1-AC-28).
    let x = |seconds: f32| inner.left() + inner.width() * seconds / 6.0;
    let mut tops = Vec::new();
    for (number, dim, start, end) in [
        (1, false, 0.0, 1.0),
        (2, true, 0.5, 1.5),
        (5, true, 3.0, 4.0),
    ] {
        let (left, right, top) = extent(&painted, inner, pad_tone(number, dim))
            .unwrap_or_else(|| panic!("the Overview marks the Chop of A{number}"));
        assert!(
            (left - x(start)).abs() <= 1.0 && (right - x(end)).abs() <= 1.0,
            "the marker of A{number} spans {}..{}: {left}..{right}",
            x(start),
            x(end)
        );
        tops.push(top);
    }
    assert!(
        (tops[0] - tops[1]).abs() >= 1.0,
        "the overlapping markers of A1 and A2 are stacked: tops {tops:?}"
    );
    for dim in [false, true] {
        assert!(
            extent(&painted, inner, pad_tone(3, dim)).is_none(),
            "the Chop of A3, from another Source, has no marker"
        );
    }
}

#[test]
fn m1_ac_06_the_zoom_shows_the_selected_chop_with_margins_and_the_strip_marks_it() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    assert!(
        is_toggled(&harness, "Chop A1, 1.00 s"),
        "A1 starts selected"
    );

    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();

    assert!(is_toggled(&harness, "Chop A5, 1.00 s"));
    assert!(!is_toggled(&harness, "Chop A1, 1.00 s"));
    assert!(!is_toggled(&harness, "Chop A2, 1.00 s"));
    assert!(
        is_toggled(&harness, "Pad A5, key Q, Chop 1.00 s"),
        "A5's Pad is selected"
    );
    // A5 lasts 3–4 s: the Zoom shows 2–5 s, so the Chop fills its middle third.
    let zoom = rect_of(&harness, "Zoom");
    let painted = painted(&harness);
    let (left, right, _) =
        extent(&painted, zoom, pad_tone(5, false)).expect("A5 is drawn bright in the Zoom");
    let (third, two_thirds) = (
        zoom.left() + zoom.width() / 3.0,
        zoom.left() + zoom.width() * 2.0 / 3.0,
    );
    // Its edges' grab tabs reach half their width past each edge.
    let tab = s4mpler_ui::tokens().component.zoom_tab_w / 2.0 + 1.0;
    assert!(
        (left - third).abs() <= tab && (right - two_thirds).abs() <= tab,
        "A5 spans {third}..{two_thirds} of the Zoom: {left}..{right}"
    );
    assert!(
        extent(&painted, zoom, wave_idle()).is_some(),
        "the margins show the Source outside Chops"
    );
    assert!(
        extent(&painted, zoom, pad_tone(1, true)).is_none(),
        "A1 (0–1 s) is outside the Zoom"
    );
}

#[test]
fn m1_ac_28_a_pad_its_chop_strip_entry_and_its_overview_marker_share_its_colour() {
    let device = SimulatedDevice::new();
    let harness = chop_view(&device);
    let painted = painted(&harness);
    let overview = overview_inner(&harness);
    let has = |rect: Rect, color| extent(&painted, rect, color).is_some();

    // A1 is selected: bright everywhere, never dim.
    for (label, rect) in [
        ("Pad A1", rect_of(&harness, "Pad A1, key 1, Chop 1.00 s")),
        ("Chop Strip entry A1", rect_of(&harness, "Chop A1, 1.00 s")),
        ("Overview", overview),
    ] {
        assert!(has(rect, pad_tone(1, false)), "{label} shows pad-01");
    }
    for (label, rect) in [
        ("Pad A1", rect_of(&harness, "Pad A1, key 1, Chop 1.00 s")),
        ("Chop Strip entry A1", rect_of(&harness, "Chop A1, 1.00 s")),
    ] {
        assert!(!has(rect, pad_tone(1, true)), "{label} shows no pad-01-dim");
    }
    // A2 is not: its Chop is in the -dim tone on the Pad, the Strip and the Overview.
    for (label, rect) in [
        ("Pad A2", rect_of(&harness, "Pad A2, key 2, Chop 1.00 s")),
        ("Chop Strip entry A2", rect_of(&harness, "Chop A2, 1.00 s")),
        ("Overview", overview),
    ] {
        assert!(has(rect, pad_tone(2, true)), "{label} shows pad-02-dim");
    }
}

#[test]
fn clicking_the_overview_sets_the_playhead() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    assert_eq!(playhead(&harness), "0:00.000");

    harness.get_by_label("Overview").click();
    harness.run();

    assert_eq!(playhead(&harness), "0:03.000", "the middle of a 6 s Source");
}

#[test]
fn clicking_the_zoom_sets_the_playhead() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();

    harness.get_by_label("Zoom").click();
    harness.run();

    assert_eq!(
        playhead(&harness),
        "0:03.500",
        "the middle of the Zoom's 2–5 s"
    );
}

#[test]
fn space_plays_the_shown_source_from_the_playhead_and_stops_where_it_is() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Overview").click();
    harness.run();
    let from = 3 * RATE;

    press(&mut harness, Key::Space);
    let played: Vec<[f32; 2]> = (0..3).flat_map(|_| device.render_buffer()).collect();
    for (offset, frame) in played.iter().enumerate() {
        let expected = ramp(from + offset as u64);
        assert!(
            (frame[0] - expected[0]).abs() <= 1e-6 && (frame[1] - expected[1]).abs() <= 1e-6,
            "frame {offset} plays Source frame {}: {frame:?}",
            from + offset as u64
        );
    }

    press(&mut harness, Key::Space);
    let after = device.render_buffer();
    assert!(
        after.iter().flatten().all(|&sample| sample == 0.0),
        "the Source stops at the next buffer"
    );
    harness.run();
    let stopped = from + 3 * BUFFER_FRAMES as u64;
    assert_eq!(
        playhead(&harness),
        "0:03.008",
        "the playhead stays where playback stopped, frame {stopped}"
    );

    press(&mut harness, Key::Space);
    let resumed = device.render_buffer();
    let expected = ramp(stopped);
    assert!(
        (resumed[0][0] - expected[0]).abs() <= 1e-6,
        "Space plays again from where it stopped: {:?}",
        resumed[0]
    );
}

#[test]
fn m1_chop_view_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project_rendered(&device, project, sources);
    show_chop_view(&mut harness);

    harness.snapshot("m1_chop_view");
}

#[test]
fn m1_chop_view_move_to_pad_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project_rendered(&device, project, sources);
    show_chop_view(&mut harness);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "MOVE TO PAD…")
        .click();
    harness.run();

    harness.snapshot("m1_chop_view_move_to_pad");
}

/// #26 for the Chop View: with the test Kit `kit-swap` made active at runtime, nothing in
/// the next frame is painted in a colour of the Instrument Kit. Reads the tessellated
/// frame, so it runs without a GPU.
#[test]
fn m1_ac_33_the_chop_view_uses_a_new_kit_from_the_next_frame() {
    const KIT_SWAP: &str = include_str!("../../s4mpler-gallery/tests/kits/kit-swap/kit.json");
    let instrument: Vec<Color32> = INSTRUMENT
        .match_indices('#')
        .filter_map(|(at, _)| {
            let hex = INSTRUMENT.get(at + 1..at + 7)?;
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
            Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?))
        })
        .collect();
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    assert!(
        painted(&harness)
            .iter()
            .any(|(_, color)| instrument.contains(color)),
        "the Chop View starts with the Instrument Kit"
    );

    let kit_swap = s4mpler_ui::Kit::from_json(KIT_SWAP).expect("kit-swap is a valid Kit");
    s4mpler_ui::set_kit(&harness.ctx, kit_swap);
    harness.step();

    let found: Vec<(Pos2, Color32)> = painted(&harness)
        .into_iter()
        .filter(|(_, color)| instrument.contains(color))
        .take(5)
        .collect();
    assert!(
        found.is_empty(),
        "Instrument colours after the swap: {found:?}"
    );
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

/// The frames of a 6 s Source under `x` in the Overview, one point either side: the
/// first and the last frame the point could stand for.
fn overview_frames(inner: Rect, x: f32) -> std::ops::RangeInclusive<u64> {
    let frame =
        |x: f32| (f64::from((x - inner.left()) / inner.width()) * SOURCE_FRAMES as f64) as u64;
    frame(x - 1.0)..=frame(x + 1.0)
}

/// The Chop the Project holds on `pad`.
fn chop_on(harness: &Harness<'static, App>, pad: PadId) -> Option<Chop> {
    harness.state().project().pad(pad).chop
}

/// Plays `key` once and returns the first buffer the device plays, at full velocity, then
/// stops the Pad.
fn play(harness: &mut Harness<'static, App>, device: &SimulatedDevice, key: Key) -> Vec<[f32; 2]> {
    press(harness, key);
    let played = at_full_velocity(&device.render_buffer());
    harness.key_press_modifiers(eframe::egui::Modifiers::SHIFT, key);
    harness.run();
    for _ in 0..2 {
        device.render_buffer();
    }
    played
}

/// Whether `played` is the Source from frame `start` on, as the ramp tells.
fn plays_from(played: &[[f32; 2]], start: u64) -> bool {
    played.iter().enumerate().all(|(offset, frame)| {
        let expected = ramp(start + offset as u64);
        (frame[0] - expected[0]).abs() <= 1e-6 && (frame[1] - expected[1]).abs() <= 1e-6
    })
}

#[test]
fn m1_ac_07_a_range_dragged_in_the_overview_becomes_a_chop_with_return() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let inner = overview_inner(&harness);
    let x = |seconds: f32| inner.left() + inner.width() * seconds / 6.0;
    let y = inner.center().y;

    drag(&mut harness, Pos2::new(x(2.0), y), Pos2::new(x(2.5), y));
    press(&mut harness, Key::Enter);

    // A1 is selected and holds a Chop, so the next empty Pad of Bank A takes it: A4.
    let chop = chop_on(&harness, pad(Bank::A, 4)).expect("A4 holds the new Chop");
    assert_eq!(chop.source, SourceId(0), "the Chop is of the shown Source");
    assert!(
        overview_frames(inner, x(2.0)).contains(&chop.start.0)
            && overview_frames(inner, x(2.5)).contains(&chop.end.0),
        "the Chop spans the dragged 2–2.5 s: {chop:?}"
    );
    let played = play(&mut harness, &device, Key::Num4);
    assert!(
        plays_from(&played, chop.start.0),
        "key 4 plays the new Chop from its start: {:?}",
        &played[..2]
    );
}

fn make_chop_enabled(harness: &Harness<'static, App>) -> bool {
    !harness
        .get_by_role_and_label(Role::Button, "MAKE CHOP, Return")
        .accesskit_node()
        .is_disabled()
}

#[test]
fn m1_ac_07_a_range_dragged_in_the_zoom_becomes_a_chop_with_the_make_chop_button() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();
    assert!(
        !make_chop_enabled(&harness),
        "Make Chop is disabled while nothing is selected"
    );
    // A5 lasts 3–4 s, so the Zoom shows 2–5 s.
    let zoom = rect_of(&harness, "Zoom");
    let x = |seconds: f32| zoom.left() + zoom.width() * (seconds - 2.0) / 3.0;
    let y = zoom.center().y;

    drag(&mut harness, Pos2::new(x(4.25), y), Pos2::new(x(4.75), y));
    assert!(
        make_chop_enabled(&harness),
        "a selected range enables Make Chop"
    );
    harness.get_by_label("MAKE CHOP, Return").click();
    harness.run();

    // A5 is selected and holds a Chop, so the next empty Pad after it takes it: A6.
    let chop = chop_on(&harness, pad(Bank::A, 6)).expect("A6 holds the new Chop");
    let frames = |seconds: f32| (f64::from(seconds) * RATE as f64) as u64;
    // One point of the Zoom spans 3 s over its width.
    let point = (3 * RATE) as f32 / zoom.width();
    assert!(
        (chop.start.0 as f32 - frames(4.25) as f32).abs() <= point
            && (chop.end.0 as f32 - frames(4.75) as f32).abs() <= point,
        "the Chop spans the dragged 4.25–4.75 s: {chop:?}"
    );
    assert!(
        !make_chop_enabled(&harness),
        "the range is used up once it is a Chop"
    );
    let played = play(&mut harness, &device, Key::W);
    assert!(
        plays_from(&played, chop.start.0),
        "key W plays the new Chop"
    );
}

#[test]
fn m1_ac_07_return_without_a_selected_range_makes_no_chop() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let before = harness.state().project().clone();

    press(&mut harness, Key::Enter);

    assert_eq!(*harness.state().project(), before);
}

#[test]
fn m1_ac_21_undo_and_redo_take_back_and_restore_a_new_chop_and_its_sound() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let inner = overview_inner(&harness);
    let x = |seconds: f32| inner.left() + inner.width() * seconds / 6.0;
    let y = inner.center().y;
    drag(&mut harness, Pos2::new(x(2.0), y), Pos2::new(x(2.5), y));
    press(&mut harness, Key::Enter);
    let a4 = pad(Bank::A, 4);
    let chop = chop_on(&harness, a4).expect("A4 holds the new Chop");

    harness.key_press_modifiers(eframe::egui::Modifiers::COMMAND, Key::Z);
    harness.run();

    assert_eq!(chop_on(&harness, a4), None, "⌘Z takes the Chop back");
    assert!(
        harness.query_by_label("Pad A4, key 4").is_some(),
        "Pad A4 shows empty again"
    );
    let played = play(&mut harness, &device, Key::Num4);
    assert!(
        played.iter().flatten().all(|&sample| sample == 0.0),
        "Pad A4 is silent again"
    );

    harness.key_press_modifiers(
        eframe::egui::Modifiers::COMMAND | eframe::egui::Modifiers::SHIFT,
        Key::Z,
    );
    harness.run();

    assert_eq!(chop_on(&harness, a4), Some(chop), "⇧⌘Z restores the Chop");
    let played = play(&mut harness, &device, Key::Num4);
    assert!(
        plays_from(&played, chop.start.0),
        "Pad A4 plays the Chop again"
    );
}

#[test]
fn m1_ac_10_with_all_64_pads_holding_chops_a_new_chop_fails_with_a_message() {
    let (project, sources) = project();
    let mut full = OpenProject::new(project);
    for pad in PadId::all() {
        if full.project().pad(pad).chop.is_none() {
            full.apply(Edit::CreateChop {
                chop: Chop {
                    source: SourceId(0),
                    start: SourceFrames(0),
                    end: SourceFrames(RATE),
                },
                selected: pad,
                bank: Bank::A,
            })
            .expect("the Pad is empty");
        }
    }
    let device = SimulatedDevice::new();
    let mut harness = start_app_with_project(&device, full.project().clone(), sources);
    show_chop_view(&mut harness);
    let before = harness.state().project().clone();
    let inner = overview_inner(&harness);
    let x = |seconds: f32| inner.left() + inner.width() * seconds / 6.0;
    let y = inner.center().y;
    drag(&mut harness, Pos2::new(x(2.0), y), Pos2::new(x(2.5), y));

    press(&mut harness, Key::Enter);

    assert_eq!(
        *harness.state().project(),
        before,
        "the Project is unchanged"
    );
    harness.get_by_label("The Chop can't be made: all 64 Pads hold Chops.");
    assert!(
        harness
            .query_by_label("Pad A4, key 4, Chop 1.00 s")
            .is_some(),
        "A4 keeps its Chop"
    );
}

#[test]
fn the_selected_chop_panel_shows_start_end_and_length_in_time_and_frames() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();

    harness.get_by_label("Chop A5");
    harness.get_by_label("ramp.wav");
    // A5 lasts 3–4 s of a 48 kHz Source.
    for (name, time, frames) in [
        ("START", "0:03.000", "144 000 frames"),
        ("END", "0:04.000", "192 000 frames"),
        ("LENGTH", "1.000 s", "48 000 frames"),
    ] {
        let readout = harness.get_by_role_and_label(Role::TextInput, name);
        assert_eq!(
            readout.accesskit_node().value().as_deref(),
            Some(time),
            "{name}"
        );
        harness.get_by_label(frames);
    }
}

#[test]
fn the_whole_chop_view_with_all_16_pads_of_the_bank_fits_the_window() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();
    let window = Rect::from_min_size(Pos2::ZERO, s4mpler_app::window_size());

    let pads: Vec<Rect> = harness
        .get_all_by_label_contains("Pad A")
        .filter(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|l| l.contains(", key "))
        })
        .map(|node| node.rect())
        .collect();
    assert_eq!(pads.len(), 16, "the 16 Pads of Bank A are laid out");
    for (name, rect) in pads.iter().map(|rect| ("a Pad", *rect)).chain([
        ("the Chop Strip", rect_of(&harness, "Chop A5, 1.00 s")),
        ("the Overview", rect_of(&harness, "Overview")),
        ("the Zoom", rect_of(&harness, "Zoom")),
        ("Make Chop", rect_of(&harness, "MAKE CHOP, Return")),
        (
            "the Selected Chop panel",
            harness
                .get_by_role_and_label(Role::TextInput, "LENGTH")
                .rect(),
        ),
        (
            "the Selected Chop commands",
            harness
                .get_by_role_and_label(Role::Button, "DELETE CHOP")
                .rect(),
        ),
    ]) {
        assert!(
            window.contains_rect(rect),
            "{name} at {rect:?} lies inside the window {window:?}"
        );
    }
    let zoom = rect_of(&harness, "Zoom");
    // The accessible Zoom is its well; the ruler sits on top of it.
    let tokens = s4mpler_ui::tokens();
    let ruler_height = tokens.text.value_sm.line_height + tokens.space.s1;
    // The Zoom is the main editing surface: at least 160 tall with its ruler, and at
    // least the least height its widget keeps.
    let least = tokens.component.zoom_min_h.max(160.0);
    assert!(
        zoom.height() + ruler_height >= least,
        "the Zoom's ruler ({ruler_height}) and well ({zoom:?}) are at least {least} tall"
    );
    let top_of_pads = pads
        .iter()
        .map(|rect| rect.top())
        .fold(rect_of(&harness, "BANK").top(), f32::min);
    // The Bank row sits `space-3` under the top of the Pads' panel.
    assert!(
        zoom.bottom() + tokens.space.s3 <= top_of_pads,
        "the Zoom ({zoom:?}) ends above the Pads' panel ({top_of_pads})"
    );
}

/// The centre of the Pad whose accessible name starts with `name`, e.g. "Pad A4, key 4".
fn pad_centre(harness: &Harness<'static, App>, name: &str) -> Pos2 {
    harness
        .get_all_by_label_contains(name)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with(name))
        })
        .unwrap_or_else(|| panic!("a Pad named {name}"))
        .rect()
        .center()
}

/// Undoes the last edit with ⌘Z.
fn undo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(eframe::egui::Modifiers::COMMAND, Key::Z);
    harness.run();
}

fn is_silent(played: &[[f32; 2]]) -> bool {
    played.iter().flatten().all(|&sample| sample == 0.0)
}

#[test]
fn m1_ac_31_dragging_a_pad_onto_an_empty_pad_moves_its_chop_there_in_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let before = harness.state().project().clone();
    let (a1, a4) = (pad(Bank::A, 1), pad(Bank::A, 4));

    let (from, to) = (
        pad_centre(&harness, "Pad A1, key 1"),
        pad_centre(&harness, "Pad A4, key 4"),
    );
    drag(&mut harness, from, to);

    let project = harness.state().project().clone();
    assert_eq!(
        project.pad(a4),
        before.pad(a1),
        "A4 holds A1's Chop and Pad Settings"
    );
    assert_eq!(project.pad(a1), &Pad::default(), "A1 is left empty");
    assert!(
        harness.query_by_label("Pad A1, key 1").is_some(),
        "Pad A1 shows empty"
    );
    let played = play(&mut harness, &device, Key::Num4);
    assert!(plays_from(&played, 0), "key 4 plays A1's old Chop");
    assert!(
        is_silent(&play(&mut harness, &device, Key::Num1)),
        "key 1 is silent"
    );

    undo(&mut harness);

    assert_eq!(*harness.state().project(), before, "one ⌘Z undoes the move");
    assert!(
        plays_from(&play(&mut harness, &device, Key::Num1), 0),
        "key 1 plays A1's Chop again"
    );
}

#[test]
fn m1_ac_31_dragging_a_large_pad_onto_a_pad_with_a_chop_swaps_them_in_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    // The app starts in the Play View, with the large Pads.
    let mut harness = start_app_with_project(&device, project, sources);
    let before = harness.state().project().clone();
    let (a2, a5) = (pad(Bank::A, 2), pad(Bank::A, 5));

    let (from, to) = (
        pad_centre(&harness, "Pad A2, key 2"),
        pad_centre(&harness, "Pad A5, key Q"),
    );
    drag(&mut harness, from, to);

    let project = harness.state().project().clone();
    assert_eq!(project.pad(a2), before.pad(a5), "A2 holds A5's Chop");
    assert_eq!(project.pad(a5), before.pad(a2), "A5 holds A2's Chop");
    // The pointer press that started the drag played A2; stop it before listening.
    harness.key_press_modifiers(eframe::egui::Modifiers::SHIFT, Key::Num2);
    harness.run();
    for _ in 0..2 {
        device.render_buffer();
    }
    let second = |s: u64| s * RATE;
    assert!(
        plays_from(&play(&mut harness, &device, Key::Num2), second(3)),
        "key 2 plays A5's old Chop, from 3 s"
    );
    assert!(
        plays_from(&play(&mut harness, &device, Key::Q), second(1) / 2),
        "key Q plays A2's old Chop, from 0.5 s"
    );

    undo(&mut harness);

    assert_eq!(*harness.state().project(), before, "one ⌘Z undoes the swap");
    assert!(
        plays_from(&play(&mut harness, &device, Key::Num2), second(1) / 2),
        "key 2 plays its own Chop again"
    );
}

/// ⌘Z and key 2 in one frame of the app (#156): the undo gives Pad A2 its own Chop back, then
/// key 2 presses it. Pressed with the Chop the undo takes away, A5's, it would play from 3 s
/// and end within 2 ms.
#[test]
fn issue_156_a_pad_pressed_in_the_frame_that_gives_it_a_chop_plays_that_chop() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project(&device, project, sources);
    let (from, to) = (
        pad_centre(&harness, "Pad A2, key 2"),
        pad_centre(&harness, "Pad A5, key Q"),
    );
    drag(&mut harness, from, to);
    let a2_chop = chop_on(&harness, pad(Bank::A, 2)).expect("A2 holds A5's Chop");
    assert_eq!(a2_chop.start, SourceFrames(3 * RATE), "A2 holds A5's Chop");
    // The pointer press that started the drag played A2; stop it before listening.
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Num2);
    harness.run();
    for _ in 0..2 {
        device.render_buffer();
    }

    // Straight into the input of the next frame: queued, each event would get a frame.
    let pressed = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    harness.input_mut().events.extend([
        pressed(Key::Z, Modifiers::COMMAND),
        pressed(Key::Num2, Modifiers::NONE),
    ]);
    harness.step();

    assert!(
        plays_from(&at_full_velocity(&device.render_buffer()), RATE / 2),
        "key 2 plays A2's own Chop, from 0.5 s, for the whole buffer"
    );
}

#[test]
fn m1_ac_21_delete_chop_in_the_selected_chop_panel_deletes_the_chop_in_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();
    let before = harness.state().project().clone();
    let a5 = pad(Bank::A, 5);

    harness
        .get_by_role_and_label(Role::Button, "DELETE CHOP")
        .click();
    harness.run();

    assert_eq!(chop_on(&harness, a5), None, "A5 holds no Chop");
    assert!(
        harness.query_by_label("Pad A5, key Q").is_some(),
        "Pad A5 shows empty"
    );
    assert!(
        is_silent(&play(&mut harness, &device, Key::Q)),
        "key Q is silent"
    );

    undo(&mut harness);

    assert_eq!(
        *harness.state().project(),
        before,
        "one ⌘Z undoes the delete"
    );
    assert!(
        plays_from(&play(&mut harness, &device, Key::Q), 3 * RATE),
        "key Q plays A5's Chop again"
    );
}

/// Selects the Chop named `label` in the strip and deletes it with Delete Chop.
fn delete_chop(harness: &mut Harness<'static, App>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "DELETE CHOP")
        .click();
    harness.run();
}

/// Fills the Chop queue as a stalled device leaves it: A1's Chop deleted, then brought back
/// and deleted again by undo and redo, each a swap, while the device renders nothing.
fn fill_chop_queue(harness: &mut Harness<'static, App>, device: &SimulatedDevice) {
    delete_chop(harness, "Chop A1, 1.00 s");
    device.render_buffer();
    for _ in 0..CHOP_QUEUE_CAPACITY / 2 {
        undo(harness);
        harness.key_press_modifiers(
            eframe::egui::Modifiers::COMMAND | eframe::egui::Modifiers::SHIFT,
            Key::Z,
        );
        harness.run();
    }
}

/// A Chop brought back while the device stalls, with the Chop queue full, is sent again once
/// the device renders, and its Pad's next press plays it (#157).
#[test]
fn issue_157_a_chop_the_full_queue_had_no_room_for_plays_from_the_next_press() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let a5 = pad(Bank::A, 5);
    let chop = chop_on(&harness, a5);
    delete_chop(&mut harness, "Chop A5, 1.00 s");
    fill_chop_queue(&mut harness, &device);
    // A1's delete undone, then A5's.
    undo(&mut harness);
    undo(&mut harness);
    assert_eq!(chop_on(&harness, a5), chop, "A5's Chop is back");

    device.render_buffer();

    assert!(
        plays_from(&play(&mut harness, &device, Key::Q), 3 * RATE),
        "key Q plays A5's Chop"
    );
}

/// A Pad shows the Chop the Project holds, also while the engine still has another: A5's
/// Chop deleted and the delete undone with the Chop queue full (#157).
#[test]
fn issue_157_a_pad_shows_its_chop_again_when_its_delete_is_undone_with_the_queue_full() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    fill_chop_queue(&mut harness, &device);
    delete_chop(&mut harness, "Chop A5, 1.00 s");
    assert!(
        harness.query_by_label("Pad A5, key Q").is_some(),
        "Pad A5 shows empty"
    );

    undo(&mut harness);

    assert!(
        harness
            .query_by_label("Pad A5, key Q, Chop 1.00 s")
            .is_some(),
        "Pad A5 shows its Chop again"
    );
}

#[test]
fn play_chop_in_the_selected_chop_panel_plays_the_selected_chop() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();

    harness
        .get_by_role_and_label(Role::Button, "PLAY CHOP")
        .click();
    harness.run();

    assert!(
        plays_from(&at_full_velocity(&device.render_buffer()), 3 * RATE),
        "Play Chop plays A5's Chop from its start"
    );
}

#[test]
fn m1_ac_31_move_to_pad_moves_the_selected_chop_to_a_pad_of_another_bank_in_one_undoable_edit() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    harness.get_by_label("Chop A5, 1.00 s").click();
    harness.run();
    let before = harness.state().project().clone();
    let (a5, c3) = (pad(Bank::A, 5), pad(Bank::C, 3));

    harness
        .get_by_role_and_label(Role::Button, "MOVE TO PAD…")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::RadioButton, "C")
        .click();
    harness.run();
    let window = Rect::from_min_size(Pos2::ZERO, s4mpler_app::window_size());
    for (role, name) in [
        (Role::RadioButton, "A"),
        (Role::Button, "C1"),
        (Role::Button, "C16"),
    ] {
        let rect = harness.get_by_role_and_label(role, name).rect();
        assert!(
            window.contains_rect(rect),
            "{name} at {rect:?} lies inside the window"
        );
    }
    harness.get_by_role_and_label(Role::Button, "C3").click();
    harness.run();

    let project = harness.state().project().clone();
    assert_eq!(project.pad(c3), before.pad(a5), "C3 holds A5's Chop");
    assert_eq!(project.pad(a5), &Pad::default(), "A5 is left empty");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "C3")
            .is_none(),
        "the list closes"
    );
    assert!(
        harness
            .query_by_label("Pad C3, key 3, Chop 1.00 s")
            .is_some(),
        "the moved Chop stays selected, so Bank C shows"
    );
    assert!(
        plays_from(&play(&mut harness, &device, Key::Num3), 3 * RATE),
        "key 3 plays the moved Chop in Bank C"
    );

    undo(&mut harness);

    assert_eq!(*harness.state().project(), before, "one ⌘Z undoes the move");
}

/// Presses the pointer on `from` and moves it, button held, to `to`, without letting go.
fn drag_over(harness: &mut Harness<'static, App>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for step in 1..=4 {
        harness.hover_at(from.lerp(to, step as f32 / 4.0));
        harness.step();
    }
    harness.run();
}

#[test]
fn m1_ac_31_a_pad_dragged_over_another_shows_whether_the_drop_moves_or_swaps() {
    let device = SimulatedDevice::new();
    let mut harness = chop_view(&device);
    let from = pad_centre(&harness, "Pad A1, key 1");
    let (a4, a5) = (
        pad_centre(&harness, "Pad A4, key 4"),
        pad_centre(&harness, "Pad A5, key Q"),
    );

    drag_over(&mut harness, from, a4);
    assert!(
        harness
            .query_by_label("Pad A4, key 4, Drop: move")
            .is_some(),
        "the empty A4 shows a move"
    );

    // Further on, button still held.
    harness.hover_at(a5);
    harness.run();
    assert!(
        harness
            .query_by_label("Pad A5, key Q, Chop 1.00 s, Drop: swap")
            .is_some(),
        "A5, which holds a Chop, shows a swap"
    );
    assert!(
        harness.query_by_label("Pad A4, key 4").is_some(),
        "A4 no longer shows a drop"
    );
}
