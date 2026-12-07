//! Seam 4 of ADR-0010: the Chop View showing a Source, on a simulated audio device.
//!
//! Until Chops can be made in the app (#35), the tests open a Project whose Chops they
//! generate.

mod support;

use std::time::{Duration, Instant};

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Color32, Key, Pos2, Rect, epaint::Primitive};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{
    BUFFER_FRAMES, SimulatedDevice, start_app_with_project, start_app_with_project_rendered,
};

const RATE: u64 = 48_000;
/// The shown Source lasts 6 s.
const SOURCE_FRAMES: u64 = 6 * RATE;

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
    press(&mut harness, Key::Tab);
    wait_for_waveforms(&mut harness);
    harness
}

/// Steps the app until it has built the peaks of every Source.
fn wait_for_waveforms(harness: &mut Harness<'static, App>) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !harness.state().waveforms_ready() {
        assert!(Instant::now() < deadline, "the peaks are built within 30 s");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run();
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
fn tab_switches_between_the_play_view_and_the_chop_view() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project(&device, project, sources);
    assert!(
        shows_view(&harness, "PLAY"),
        "the app opens in the Play View"
    );
    assert!(harness.query_by_label("Overview").is_none());
    assert!(harness.query_by_label("SOURCES").is_none());

    press(&mut harness, Key::Tab);
    assert!(shows_view(&harness, "CHOP"), "Tab shows the Chop View");
    harness.get_by_label("Overview");
    harness.get_by_label("Zoom");
    harness.get_by_label("SOURCES");
    harness.get_by_label("Pad A1, key 1, Chop 1.00 s");

    press(&mut harness, Key::Tab);
    assert!(
        shows_view(&harness, "PLAY"),
        "Tab shows the Play View again"
    );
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
    let tab = s4mpler_ui::ZOOM_TAB_WIDTH / 2.0 + 1.0;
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
    press(&mut harness, Key::Tab);
    wait_for_waveforms(&mut harness);

    harness.snapshot("m1_chop_view");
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
