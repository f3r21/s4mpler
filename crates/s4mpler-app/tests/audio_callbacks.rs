//! Seam 4 of ADR-0010: the app's audio callbacks never allocate or free memory (ADR-0005).
//! The simulated device runs both of them under `assert_no_alloc`, so an allocation or a
//! free inside one aborts this test binary.

mod support;

use cpal::{Error, ErrorKind};
use eframe::egui::accesskit::Role;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use s4mpler_app::{App, SourceAudio, log_subscriber};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, Hit, OpenProject, PadId, PatternId, Project, Repeats,
    SongEntry, Source, SourceFrames, SourceId, Ticks, Velocity,
};
use support::{
    SimulatedDevice, show_chop_view, show_pad_settings, show_play_view, start_app,
    start_app_with_project,
};
use tempfile::TempDir;
use tracing_subscriber::util::SubscriberInitExt as _;

/// The stream errors the app keeps until it logs them: `ERROR_QUEUE_CAPACITY` in
/// `src/audio.rs`.
const ERROR_QUEUE_CAPACITY: usize = 64;

const RATE: u32 = 48_000;
const VERSE: PatternId = PatternId(0);
const CHORUS: PatternId = PatternId(1);

#[test]
fn issue_124_the_error_callback_neither_allocates_nor_frees_when_the_error_queue_is_full() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);

    // Each error owns its message, which freeing the error would free too.
    for number in 1..=ERROR_QUEUE_CAPACITY + 1 {
        let message = format!("simulated failure {number}");
        device.report_error(Error::with_message(ErrorKind::BackendError, message));
    }
    harness.run();

    let log = std::fs::read_to_string(&log).expect("the log file is readable");
    let logged = log
        .lines()
        .filter(|line| line.contains("audio output failed: simulated failure "))
        .count();
    assert_eq!(
        logged, ERROR_QUEUE_CAPACITY,
        "the queue was full when the last error came:\n{log}"
    );
}

fn a1() -> PadId {
    PadId::new(Bank::A, 1).expect("1 is a Pad number")
}

/// A Project whose one Source, two seconds at 0.5, is the Chop of Pad A1; the Patterns
/// Verse and Chorus, each one bar of 4/4 with a Hit of Pad A1 at its start; and a Song of
/// both.
fn project() -> (Project, SourceAudio) {
    let (id, frames) = (SourceId(0), 2 * RATE as usize);
    let length = SourceFrames(frames as u64);
    let hit = |pattern| Edit::AddHit {
        pattern,
        hit: Hit {
            tick: Ticks(0),
            pad: a1(),
            velocity: Velocity::new(127).expect("in range"),
            length: Ticks(240),
        },
    };
    let rename = |pattern, name: &str| Edit::RenamePattern {
        pattern,
        name: name.to_owned(),
    };
    let entry = |pattern| {
        Edit::AddSongEntry(SongEntry {
            pattern,
            repeats: Repeats::new(1).expect("1 to 99 repeats"),
        })
    };
    let mut project = OpenProject::new(Project::new());
    for edit in [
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
        Edit::CreatePattern,
        rename(VERSE, "Verse"),
        rename(CHORUS, "Chorus"),
        hit(VERSE),
        hit(CHORUS),
        entry(VERSE),
        entry(CHORUS),
    ] {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), vec![[0.5; 2]; frames]);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn press_with(harness: &mut Harness<'static, App>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

fn click(harness: &mut Harness<'static, App>, name: &str) {
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run();
}

fn sounds(buffer: &[[f32; 2]]) -> bool {
    buffer.iter().flatten().any(|&sample| sample != 0.0)
}

/// Clicks the Pattern called `name` in the Pattern list.
fn choose(harness: &mut Harness<'static, App>, name: &str) {
    let name = format!(", {name}, ");
    harness
        .get_by(|node| {
            node.role() == Role::ListItem && node.label().is_some_and(|label| label.contains(&name))
        })
        .click();
    harness.run();
}

/// Clicks the Step `step`, from 0, of Pad A1 in the Grid of the current Pattern, one bar
/// of 4/4.
fn add_hit(harness: &mut Harness<'static, App>, step: u8) {
    let row = harness.get_by_label("Row A1").rect();
    let grid = harness.get_by_role_and_label(Role::Grid, "Grid").rect();
    let x = grid.left() + grid.width() * (f32::from(step) + 0.5) / 16.0;
    let at = egui::pos2(x, row.center().y);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.run();
}

/// Every kind of command the app sends the audio thread, each followed by a buffer that
/// applies it, and every way the engine hands back a Chop, a Source, a Pattern or a Song
/// it no longer plays.
#[test]
fn issue_124_the_data_callback_applies_every_command_without_allocating_or_freeing() {
    let device = SimulatedDevice::new();
    let (project, sources) = project();
    let mut harness = start_app_with_project(&device, project, sources);
    // The app sends the tempo and the Metronome as it opens.
    assert!(!sounds(&device.render_buffer()), "nothing plays yet");

    // Press and release: key 1. Stop: ⇧1. Pad Settings: a pan typed in.
    press(&mut harness, Key::Num1);
    assert!(sounds(&device.render_buffer()), "key 1 plays Pad A1");
    press_with(&mut harness, Modifiers::SHIFT, Key::Num1);
    assert!(
        !sounds(&device.render_buffer()[96..]),
        "⇧1 stops it in 2 ms"
    );
    show_pad_settings(&mut harness);
    harness
        .get_by_role_and_label(Role::TextInput, "PAN")
        .set_text_value_accesskit("L100");
    harness.run();
    device.render_buffer();
    press(&mut harness, Key::Num1);
    let panned = device.render_buffer();
    assert!(
        sounds(&panned) && panned.iter().all(|&[_, right]| right == 0.0),
        "Pad A1 plays on the left only"
    );
    show_pad_settings(&mut harness);

    // Chop swaps. Deleted while Pad A1 plays, its Chop comes back once the Voice faded out;
    // brought back by undo, and deleted again by redo while nothing plays it, at once.
    show_chop_view(&mut harness);
    harness.get_by_label("Chop A1, 2.00 s").click();
    harness.run();
    click(&mut harness, "DELETE CHOP");
    assert!(
        !sounds(&device.render_buffer()[96..]),
        "the Voice fades out"
    );
    device.render_buffer();
    press_with(&mut harness, Modifiers::COMMAND, Key::Z);
    device.render_buffer();
    press_with(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    device.render_buffer();
    press_with(&mut harness, Modifiers::COMMAND, Key::Z);
    device.render_buffer();
    press(&mut harness, Key::Num1);
    assert!(sounds(&device.render_buffer()), "the Chop is back");
    press_with(&mut harness, Modifiers::SHIFT, Key::Num1);
    device.render_buffer();

    // Source play and stop: Space, twice. Played again, the Source comes back.
    press(&mut harness, Key::Space);
    assert!(sounds(&device.render_buffer()), "Space plays the Source");
    press(&mut harness, Key::Space);
    assert!(!sounds(&device.render_buffer()), "Space stops it");
    harness.run();
    press(&mut harness, Key::Space);
    assert!(sounds(&device.render_buffer()), "Space plays it again");
    press(&mut harness, Key::Space);
    device.render_buffer();

    // The Metronome and the tempo. The Verse played; the Chorus queued, then the Verse in
    // its place, which hands back the Chorus; stopped, which hands back the queued Verse;
    // and the Count-in, which hands back the Verse played before.
    show_play_view(&mut harness);
    press(&mut harness, Key::M);
    device.render_buffer();
    harness
        .get_by_role_and_label(Role::TextInput, "Tempo")
        .set_text_value_accesskit("140");
    harness.run();
    device.render_buffer();
    press(&mut harness, Key::Space);
    assert!(sounds(&device.render_buffer()), "Space plays the Verse");
    choose(&mut harness, "Chorus");
    harness.get_by_label("Pattern 02 starts at the end of this pass.");
    device.render_buffer();
    choose(&mut harness, "Verse");
    device.render_buffer();
    press(&mut harness, Key::Space);
    device.render_buffer();
    press(&mut harness, Key::Enter);
    harness.get_by_label("STOP, Space");
    device.render_buffer();
    press(&mut harness, Key::Space);
    device.render_buffer();

    // The Song played; the Verse edited twice, which queues the edited Song twice and hands
    // back the first; the Song played again, which hands back the one before and the queued
    // one; and the Verse played, which hands back the Pattern of the Count-in.
    click(&mut harness, "PLAY SONG");
    assert!(sounds(&device.render_buffer()), "the Song plays");
    add_hit(&mut harness, 8);
    device.render_buffer();
    add_hit(&mut harness, 4);
    device.render_buffer();
    let verse = harness.state().project().pattern(VERSE).expect("the Verse");
    assert_eq!(verse.hits.len(), 3, "two Hits added to the Verse");
    click(&mut harness, "PLAY SONG");
    device.render_buffer();
    press(&mut harness, Key::Space);
    device.render_buffer();
    press(&mut harness, Key::Space);
    assert!(sounds(&device.render_buffer()), "Space plays the Verse");
    press(&mut harness, Key::Space);
    device.render_buffer();
}
