//! Seam 4 of ADR-0010: the Play View's Song strip (#136) in the app on a simulated device.
//! It plays at 48 kHz in buffers of 128 frames, so at 120 BPM a bar of 4/4 lasts 96 000
//! frames (750 buffers) and one of 3/4 72 000; every other frame below follows from those by
//! hand.

mod support;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Bars, Channels, Chop, ContentHash, Edit, Hit, OpenProject, PadId, PatternId, Project,
    Repeats, SongEntry, Source, SourceFrames, SourceId, Ticks, TimeSignature, Velocity,
};
use support::{
    SimulatedDevice, show_chop_view, show_pad_settings, show_play_view, start_app_with_project,
    start_app_with_project_rendered,
};

const RATE: u32 = 48_000;
/// One bar of 4/4 with a Hit at 0.
const VERSE: PatternId = PatternId(0);
/// One bar of 3/4 with Hits at 0 and on beat 2.
const CHORUS: PatternId = PatternId(1);
/// One bar of 4/4 with a Hit on beat 3.
const BREAK: PatternId = PatternId(2);

/// The Patterns above and a Song of `entries`, each a Pattern and its repeats. The Hits play
/// Pad A1, whose Chop is 50 frames at 0.5.
fn song_of(entries: &[(PatternId, u8)]) -> (Project, SourceAudio) {
    let a1 = PadId::new(Bank::A, 1).expect("1 is a Pad number");
    let (id, frames) = (SourceId(0), 50);
    let length = SourceFrames(frames as u64);
    let rename = |pattern, name: &str| Edit::RenamePattern {
        pattern,
        name: name.to_owned(),
    };
    let hit = |pattern, tick| Edit::AddHit {
        pattern,
        hit: Hit {
            tick: Ticks(tick),
            pad: a1,
            velocity: Velocity::new(127).expect("in range"),
            length: Ticks(240),
        },
    };
    let edits = [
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
            selected: a1,
            bank: Bank::A,
        },
        Edit::CreatePattern,
        Edit::CreatePattern,
        rename(VERSE, "Verse"),
        rename(CHORUS, "Chorus"),
        rename(BREAK, "Break"),
        Edit::SetTimeSignature {
            pattern: CHORUS,
            time_signature: TimeSignature::ThreeFour,
        },
        hit(VERSE, 0),
        hit(CHORUS, 0),
        hit(CHORUS, 960),
        hit(BREAK, 1920),
    ];
    let entries = entries.iter().map(|&(pattern, repeats)| {
        Edit::AddSongEntry(SongEntry {
            pattern,
            repeats: Repeats::new(repeats).expect("1 to 99 repeats"),
        })
    });
    let mut project = OpenProject::new(Project::new());
    for edit in edits.into_iter().chain(entries) {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), vec![[0.5; 2]; frames]);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

fn start(device: &SimulatedDevice, entries: &[(PatternId, u8)]) -> Harness<'static, App> {
    let (project, sources) = song_of(entries);
    start_app_with_project(device, project, sources)
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.step();
    harness.step();
}

fn undo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.step();
    harness.step();
}

fn redo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.step();
    harness.step();
}

fn click(harness: &mut Harness<'static, App>, name: &str) {
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.step();
    harness.step();
}

fn is_enabled(harness: &Harness<'static, App>, name: &str) -> bool {
    let button = harness.get_by_role_and_label(Role::Button, name);
    !button.accesskit_node().is_disabled()
}

/// Selects the Song Entry at `place`, from 1.
fn select(harness: &mut Harness<'static, App>, place: usize) {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .nth(place - 1)
        .expect("the Song has an entry there")
        .click();
    harness.step();
    harness.step();
}

/// Chooses the Pattern called `name` in the Pattern list.
fn choose(harness: &mut Harness<'static, App>, name: &str) {
    let name = format!(", {name}, ");
    harness
        .get_by(|node| {
            node.role() == Role::ListItem && node.label().is_some_and(|label| label.contains(&name))
        })
        .click();
    harness.step();
    harness.step();
}

/// The Song Entries of the strip, in order, without "Song Entry"; the selected one starred.
fn strip(harness: &Harness<'static, App>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| {
            let node = node.accesskit_node();
            let selected =
                node.toggled() == Some(Toggled::True) || node.is_selected() == Some(true);
            let name = node.label().expect("a Song Entry has a name");
            let name = name
                .strip_prefix("Song Entry ")
                .expect("it says what it is");
            format!("{}{name}", if selected { "*" } else { "" })
        })
        .collect()
}

/// The places, from 1, of the entries marked as playing.
fn marked(harness: &Harness<'static, App>) -> Vec<usize> {
    let strip = strip(harness).into_iter().zip(1..);
    strip
        .filter(|(name, _)| name.ends_with(", playing"))
        .map(|(_, place)| place)
        .collect()
}

/// Whether the transport bar shows that something plays.
fn plays(harness: &Harness<'static, App>) -> bool {
    let stop = harness.query_by_label("STOP, Space").is_some();
    assert_ne!(stop, harness.query_by_label("PLAY, Space").is_some());
    stop
}

/// Lets `buffers` buffers of the device play, the app following each.
fn play(harness: &mut Harness<'static, App>, device: &SimulatedDevice, buffers: usize) -> Vec<f32> {
    let mut left = Vec::new();
    for _ in 0..buffers {
        left.extend(device.render_buffer().iter().map(|[left, _]| *left));
        harness.step();
    }
    // The strip may be drawn before the app saw the last buffer.
    harness.step();
    left
}

/// The frames at which `output` starts to sound after silence, or at its beginning.
fn onsets(output: &[f32]) -> Vec<usize> {
    (0..output.len())
        .filter(|&frame| output[frame] != 0.0 && (frame == 0 || output[frame - 1] == 0.0))
        .collect()
}

fn position(harness: &Harness<'static, App>) -> String {
    let position = harness.get_by_label("Position").accesskit_node().value();
    position.expect("a Readout has a value")
}

/// The names of the Patterns whose LED is lit in the Pattern list.
fn lit(harness: &Harness<'static, App>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListItem)
        .filter_map(|node| {
            let label = node.accesskit_node().label()?;
            // "Pattern 01, Verse, 1 BAR · 4/4, playing"
            let label = label.strip_suffix(", playing")?;
            Some(label.split(", ").nth(1)?.to_owned())
        })
        .collect()
}

/// Where the Grid's playhead is, as bar.beat.Step; `None` while there is none.
fn playhead(harness: &Harness<'static, App>) -> Option<String> {
    let playhead = harness.query_by_label("Grid playhead")?;
    Some(playhead.accesskit_node().value().expect("it has a place"))
}

/// Checks that the LED of the Pattern called `name` is the only one lit, and that the Grid's
/// playhead is at `place`.
#[track_caller]
fn assert_playing(harness: &Harness<'static, App>, name: &str, place: Option<&str>) {
    assert_eq!(lit(harness), [name]);
    assert_eq!(playhead(harness).as_deref(), place);
    if let Some(place) = place {
        assert_eq!(position(harness), place);
    }
}

/// Checks that no LED is lit in the Pattern list and that the Grid has no playhead.
#[track_caller]
fn assert_none_playing(harness: &Harness<'static, App>) {
    assert_eq!(lit(harness), [""; 0]);
    assert_eq!(playhead(harness), None);
}

#[test]
fn m2_ac_17_play_song_plays_every_entry_as_often_as_it_repeats_then_stops() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 2), (CHORUS, 1), (BREAK, 1)]);
    harness.get_by_label("3 / 256");
    click(&mut harness, "PLAY SONG");
    assert!(plays(&harness));

    // The Verse lasts 1500 buffers, the Chorus 562.5, the Break 750: 2812.5 in all.
    let mut played = play(&mut harness, &device, 1499);
    assert_eq!(marked(&harness), [1]);
    assert_eq!(position(&harness), "1.4.4");
    played.extend(play(&mut harness, &device, 2));
    assert_eq!(marked(&harness), [2]);
    assert_eq!(position(&harness), "1.1.1");
    played.extend(play(&mut harness, &device, 561));
    assert_eq!(marked(&harness), [2]);
    assert_eq!(position(&harness), "1.3.4", "in the Chorus's 3/4");
    played.extend(play(&mut harness, &device, 2));
    assert_eq!(marked(&harness), [3]);
    played.extend(play(&mut harness, &device, 747));
    assert!(plays(&harness));

    played.extend(play(&mut harness, &device, 1000));
    assert!(!plays(&harness), "the transport stops by itself");
    assert_eq!(marked(&harness), [0_usize; 0]);
    assert_eq!(position(&harness), "1.1.1");
    // The Break starts at 264 000; its Hit is two beats later.
    assert_eq!(onsets(&played), [0, 96_000, 192_000, 216_000, 312_000]);

    // The report that the Song before ended doesn't end this one.
    click(&mut harness, "PLAY SONG");
    assert!(plays(&harness));
    assert_eq!(marked(&harness), [1]);
    assert_eq!(onsets(&play(&mut harness, &device, 100)), [0]);
    assert!(plays(&harness));
}

#[test]
fn m2_ac_18_play_from_entry_starts_with_the_selected_entry() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 3), (CHORUS, 1), (VERSE, 1)]);
    assert!(!is_enabled(&harness, "PLAY FROM ENTRY"), "none is selected");
    select(&mut harness, 2);
    click(&mut harness, "PLAY FROM ENTRY 2");
    assert_eq!(marked(&harness), [2]);
    let played = play(&mut harness, &device, 2000);
    assert_eq!(onsets(&played), [0, 24_000, 72_000]);
    assert!(!plays(&harness));
}

#[test]
fn m2_ac_19_a_song_takes_256_entries_of_1_to_99_repeats() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1); 255]);
    click(&mut harness, "ADD P01");
    harness.get_by_label("256 / 256");
    let message = "A Song holds at most 256 Song Entries.";
    assert!(harness.query_by_label(message).is_none());
    click(&mut harness, "ADD P01");
    harness.get_by_label(message);
    harness.get_by_label("256 / 256");

    // The strip shows its end.
    select(&mut harness, 255);
    assert!(!is_enabled(&harness, "Fewer repeats"));
    for _ in 1..99 {
        click(&mut harness, "More repeats");
    }
    assert_eq!(harness.state().project().song()[254].repeats.get(), 99);
    assert!(!is_enabled(&harness, "More repeats"));
    assert!(is_enabled(&harness, "Fewer repeats"));
}

/// Clicks `button` and checks that the strip then shows `expected`, and that undo and redo
/// bring back the Project before and after it.
fn assert_undoable(harness: &mut Harness<'static, App>, button: &str, expected: &[&str]) {
    let before = harness.state().project().clone();
    let strip_before = strip(harness);
    click(harness, button);
    let after = harness.state().project().clone();
    assert_ne!(after, before, "{button}");
    assert_eq!(strip(harness), expected, "{button}");
    undo(harness);
    assert_eq!(harness.state().project(), &before, "{button} undone");
    assert_eq!(strip(harness), strip_before, "{button} undone");
    redo(harness);
    assert_eq!(harness.state().project(), &after, "{button} redone");
    assert_same_entries(harness, expected);
}

/// Checks that the strip has the entries of `expected`, whichever is selected.
fn assert_same_entries(harness: &Harness<'static, App>, expected: &[&str]) {
    let without_star = |name: &str| name.trim_start_matches('*').to_owned();
    let shown: Vec<String> = strip(harness)
        .iter()
        .map(|name| without_star(name))
        .collect();
    let expected: Vec<String> = expected.iter().map(|name| without_star(name)).collect();
    assert_eq!(shown, expected, "redone");
}

#[test]
fn m2_ac_20_every_song_command_is_undone_and_redone() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[]);
    harness.get_by_label("No Song Entries");
    for name in [
        "Move left",
        "Move right",
        "Fewer repeats",
        "More repeats",
        "REMOVE",
    ] {
        assert!(!is_enabled(&harness, name), "{name} without an entry");
    }
    let (verse, chorus) = ("Verse, P01, ×1", "Chorus, P02, ×1");
    let place = |place: usize, entry: &str| format!("{place:02}, {entry}");

    // The first one at the end, each other after the selected one.
    assert_undoable(&mut harness, "ADD P01", &[&format!("*{}", place(1, verse))]);
    select(&mut harness, 1);
    click(&mut harness, "ADD P01");
    select(&mut harness, 1);
    choose(&mut harness, "Chorus");
    assert_undoable(
        &mut harness,
        "ADD P02",
        &[
            &place(1, verse),
            &format!("*{}", place(2, chorus)),
            &place(3, verse),
        ],
    );
    select(&mut harness, 2);
    assert_undoable(
        &mut harness,
        "Move right",
        &[
            &place(1, verse),
            &place(2, verse),
            &format!("*{}", place(3, chorus)),
        ],
    );
    select(&mut harness, 3);
    assert!(!is_enabled(&harness, "Move right"));
    click(&mut harness, "Move left");
    assert_undoable(
        &mut harness,
        "Move left",
        &[
            &format!("*{}", place(1, chorus)),
            &place(2, verse),
            &place(3, verse),
        ],
    );
    select(&mut harness, 1);
    assert!(!is_enabled(&harness, "Move left"));
    let repeats =
        |harness: &Harness<'static, App>| harness.get_by_label("Repeats").accesskit_node().value();
    assert_undoable(
        &mut harness,
        "More repeats",
        &["*01, Chorus, P02, ×2", &place(2, verse), &place(3, verse)],
    );
    assert_eq!(repeats(&harness).as_deref(), Some("×2"));
    assert_undoable(
        &mut harness,
        "Fewer repeats",
        &[
            &format!("*{}", place(1, chorus)),
            &place(2, verse),
            &place(3, verse),
        ],
    );
    assert_undoable(
        &mut harness,
        "REMOVE",
        &[&format!("*{}", place(1, verse)), &place(2, verse)],
    );
    select(&mut harness, 2);
    click(&mut harness, "REMOVE");
    assert_eq!(strip(&harness), ["*01, Verse, P01, ×1"], "the last one");
    click(&mut harness, "REMOVE");
    assert!(strip(&harness).is_empty());
    assert!(!is_enabled(&harness, "PLAY FROM ENTRY"));
}

#[test]
fn an_empty_song_stops_what_plays_and_leaves_the_transport_stopped() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[]);
    click(&mut harness, "PLAY SONG");
    assert!(!plays(&harness));

    press(&mut harness, Key::Space);
    play(&mut harness, &device, 10);
    assert!(plays(&harness));
    click(&mut harness, "PLAY SONG");
    assert!(!plays(&harness));
    assert_eq!(onsets(&play(&mut harness, &device, 800)), [0_usize; 0]);
}

/// Equal entries, so only their identity tells which one plays.
#[test]
fn the_marked_entry_stays_right_when_entries_are_moved_and_removed() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1), (VERSE, 1), (VERSE, 1), (CHORUS, 1)]);
    click(&mut harness, "PLAY SONG");
    let mut played = play(&mut harness, &device, 760);
    assert_eq!(marked(&harness), [2]);

    select(&mut harness, 2);
    click(&mut harness, "Move left");
    assert_eq!(marked(&harness), [1]);
    undo(&mut harness);
    assert_eq!(marked(&harness), [2]);
    redo(&mut harness);
    assert_eq!(marked(&harness), [1]);

    // The one that plays.
    click(&mut harness, "REMOVE");
    assert_eq!(marked(&harness), [0_usize; 0]);
    undo(&mut harness);
    assert_eq!(marked(&harness), [1]);
    // The one that played first, now second.
    select(&mut harness, 2);
    click(&mut harness, "REMOVE");
    assert_eq!(marked(&harness), [1]);
    // An entry added during the Song is not part of it.
    select(&mut harness, 1);
    click(&mut harness, "ADD P01");
    assert_eq!(marked(&harness), [1]);

    played.extend(play(&mut harness, &device, 750));
    assert_eq!(marked(&harness), [3], "the third one it started with");
    played.extend(play(&mut harness, &device, 2000));
    assert!(!plays(&harness));
    assert_eq!(
        onsets(&played),
        [0, 96_000, 192_000, 288_000, 312_000],
        "it plays the entries it started with, in their order"
    );
}

#[test]
fn the_next_entry_is_marked_when_it_is_heard() {
    let device = SimulatedDevice::new();
    // Ten buffers.
    device.set_output_latency(1280);
    let mut harness = start(&device, &[(CHORUS, 1), (VERSE, 1)]);
    click(&mut harness, "PLAY SONG");
    // The Verse is rendered from buffer 563 on.
    play(&mut harness, &device, 570);
    assert_eq!(marked(&harness), [1]);
    assert_eq!(position(&harness), "1.3.4");
    play(&mut harness, &device, 10);
    assert_eq!(marked(&harness), [2]);
    // The Song is rendered in 1312.5 buffers.
    play(&mut harness, &device, 738);
    assert!(plays(&harness), "its last buffers are not heard yet");
    assert_eq!(position(&harness), "1.4.4");
    assert_eq!(marked(&harness), [2]);
    play(&mut harness, &device, 10);
    assert!(!plays(&harness));
}

#[test]
fn m2_ac_11_a_pattern_edited_during_the_song_sounds_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 2), (CHORUS, 1), (VERSE, 1)]);
    click(&mut harness, "PLAY SONG");
    let mut played = play(&mut harness, &device, 100);
    // Entries moved and removed meanwhile don't change which Patterns play.
    select(&mut harness, 2);
    click(&mut harness, "Move left");
    select(&mut harness, 3);
    click(&mut harness, "REMOVE");
    // A Hit on beat 3 of the Verse, in the pass that plays: too late for this one.
    add_hit_on_beat_3(&mut harness);
    played.extend(play(&mut harness, &device, 2800));
    assert!(!plays(&harness));
    assert_eq!(
        onsets(&played),
        [
            0, 96_000, 144_000, // the second pass of the Verse
            192_000, 216_000, // the Chorus
            264_000, 312_000, // the Verse again
        ]
    );
}

/// Clicks the Step of Pad A1 on beat 3 of the current Pattern, one bar of 4/4, in the Grid.
fn add_hit_on_beat_3(harness: &mut Harness<'static, App>) {
    let row = harness.get_by_label("Row A1").rect();
    let grid = harness.get_by_role_and_label(Role::Grid, "Grid").rect();
    // The ninth of 16 Steps.
    let at = eframe::egui::pos2(grid.left() + grid.width() * 8.5 / 16.0, row.center().y);
    let hits = |harness: &Harness<'static, App>| {
        let patterns = harness.state().project().patterns();
        patterns
            .iter()
            .map(|pattern| pattern.hits.len())
            .sum::<usize>()
    };
    let before = hits(harness);
    for pressed in [true, false] {
        harness.event(eframe::egui::Event::PointerMoved(at));
        harness.event(eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.step();
    assert_eq!(hits(harness), before + 1);
}

#[test]
fn deleting_a_pattern_takes_its_entries_away_and_the_song_plays_on() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(CHORUS, 1), (VERSE, 1), (CHORUS, 1)]);
    let before = harness.state().project().clone();
    click(&mut harness, "PLAY SONG");
    let mut played = play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    click(&mut harness, "DELETE");
    harness.get_by_label("Pattern 02 deleted with its 2 Song Entries. ⌘Z restores it.");
    assert_eq!(strip(&harness), ["01, Verse, P01, ×1"]);
    // Another Pattern, also when it gets the id of the deleted one.
    click(&mut harness, "NEW");
    played.extend(play(&mut harness, &device, 500));
    assert_eq!(marked(&harness), [1]);
    undo(&mut harness);
    undo(&mut harness);
    assert_eq!(harness.state().project(), &before);
    assert_eq!(marked(&harness), [2]);

    played.extend(play(&mut harness, &device, 2000));
    assert!(!plays(&harness));
    assert_eq!(onsets(&played), [0, 24_000, 72_000, 168_000, 192_000]);
}

/// A Pattern made after one was deleted can get its id, its name and its Hits.
#[test]
fn a_new_pattern_equal_to_a_deleted_one_does_not_play_in_the_song() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[]);
    choose(&mut harness, "Verse");
    click(&mut harness, "DUPLICATE");
    let copy = harness.state().project().patterns()[3].clone();
    click(&mut harness, "ADD P04");
    click(&mut harness, "More repeats");
    click(&mut harness, "PLAY SONG");
    let mut played = play(&mut harness, &device, 100);
    click(&mut harness, "DELETE");
    choose(&mut harness, "Verse");
    click(&mut harness, "DUPLICATE");
    assert_eq!(harness.state().project().patterns()[3], copy);
    add_hit_on_beat_3(&mut harness);
    played.extend(play(&mut harness, &device, 1500));
    assert_eq!(onsets(&played), [0, 96_000]);
}

#[test]
fn deleting_the_pattern_of_the_selected_entry_selects_the_one_in_its_place() {
    let device = SimulatedDevice::new();
    let entries = [CHORUS, CHORUS, CHORUS, VERSE, BREAK, BREAK].map(|pattern| (pattern, 1));
    let mut harness = start(&device, &entries);
    select(&mut harness, 3);
    choose(&mut harness, "Chorus");
    click(&mut harness, "DELETE");
    assert_eq!(strip(&harness)[0], "*01, Verse, P01, ×1");
}

#[test]
fn a_button_that_is_disabled_passes_the_focus_on_so_space_does_not_play() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1), (CHORUS, 1)]);
    let focused = |harness: &Harness<'static, App>| {
        let node = harness.get_by(|node| node.is_focused());
        node.accesskit_node().label().unwrap_or_default()
    };
    select(&mut harness, 2);
    harness.get_by_label("Move left").focus();
    harness.step();
    press(&mut harness, Key::Space);
    assert_eq!(focused(&harness), "Song Entry 01, Chorus, P02, ×1");
    press(&mut harness, Key::Space);
    assert!(!plays(&harness));

    harness.get_by_label("REMOVE").focus();
    harness.step();
    press(&mut harness, Key::Space);
    press(&mut harness, Key::Space);
    assert_eq!(focused(&harness), "ADD P01");
    assert!(!plays(&harness));
}

#[test]
fn the_song_and_a_pattern_replace_each_other_and_choosing_one_changes_nothing() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 2)]);
    press(&mut harness, Key::Space);
    play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    harness.get_by_label("Pattern 02 starts at the end of this pass.");

    // The Song starts at once. Nothing is due next any more.
    click(&mut harness, "PLAY SONG");
    assert!(
        harness
            .query_by_label_contains("end of this pass")
            .is_none()
    );
    let mut played = play(&mut harness, &device, 100);
    choose(&mut harness, "Break");
    assert!(
        harness
            .query_by_label_contains("end of this pass")
            .is_none()
    );
    played.extend(play(&mut harness, &device, 700));
    assert_eq!(onsets(&played), [0, 96_000], "the Song goes on");

    // Started again, from its start.
    click(&mut harness, "PLAY SONG");
    assert_eq!(onsets(&play(&mut harness, &device, 800)), [0, 96_000]);

    // Space stops it, and then plays the Pattern chosen meanwhile.
    press(&mut harness, Key::Space);
    assert!(!plays(&harness));
    assert_eq!(marked(&harness), [0_usize; 0]);
    press(&mut harness, Key::Space);
    assert_eq!(onsets(&play(&mut harness, &device, 1000)), [48_000]);
    assert_eq!(marked(&harness), [0_usize; 0]);
    assert!(plays(&harness));
}

#[test]
fn the_song_ends_also_while_the_chop_view_shows() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(CHORUS, 1)]);
    click(&mut harness, "PLAY SONG");
    show_chop_view(&mut harness);
    play(&mut harness, &device, 600);
    show_play_view(&mut harness);
    assert!(!plays(&harness));
}

#[test]
fn the_song_strip_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1), (CHORUS, 1)]);
    let chorus = "Song Entry 02, Chorus, P02, ×1";
    harness.get_by_label(chorus).focus();
    harness.step();
    press(&mut harness, Key::Enter);
    assert_eq!(strip(&harness)[1], "*02, Chorus, P02, ×1");
    assert!(!plays(&harness));
    harness.get_by_label("Move left").focus();
    harness.step();
    press(&mut harness, Key::Space);
    assert_eq!(strip(&harness)[0], "*01, Chorus, P02, ×1");
    assert!(!plays(&harness));
}

/// As in `design/screens/m2/play-view.png`: under the Pattern list, the Pads and the Grid,
/// and over the status bar.
#[test]
fn the_song_strip_sits_under_the_rest_of_the_play_view() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1)]);
    // Also in the lowest window.
    harness.set_size(s4mpler_app::window_min_size());
    harness.run();
    let play = harness.get_by_label("PLAY SONG").rect();
    let entry = harness.get_by_label("Song Entry 01, Verse, P01, ×1").rect();
    // 12 and a 1 px border between the strip's edges and what it holds.
    let (top, bottom) = (play.top() - 13.0, entry.bottom() + 13.0);
    for above in ["Row A16", "DELETE"] {
        assert!(harness.get_by_label(above).rect().bottom() < top, "{above}");
    }
    let pad = harness.get_by_label_contains("Pad A16, ").rect();
    assert!(pad.bottom() < top, "{} and {top}", pad.bottom());
    let status = harness.get_by_label("⌘Z UNDO").rect();
    assert!(
        bottom + 16.0 < status.top(),
        "{bottom} and {}",
        status.top()
    );
    show_pad_settings(&mut harness);
    let resonance = harness.get_by_role_and_label(Role::Slider, "RESONANCE");
    let reverse = harness.get_by_label("REVERSE").rect();
    let lowest = resonance.rect().bottom().max(reverse.bottom());
    assert!(lowest < top, "{lowest} and {top}");
}

/// The row scrolls to an entry added out of view, and stays in the window.
#[test]
fn a_long_song_scrolls_to_a_new_entry() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1); 40]);
    let window = harness.ctx.content_rect();
    let right_of =
        |harness: &Harness<'static, App>, label: &str| harness.get_by_label(label).rect().right();
    assert!(right_of(&harness, "Song Entry 40, Verse, P01, ×1") > window.right());
    click(&mut harness, "ADD P01");
    harness.run();
    let right = right_of(&harness, "Song Entry 41, Verse, P01, ×1");
    assert!(right < window.right());
}

#[test]
fn issue_150_the_led_and_the_playhead_follow_the_pattern_that_is_heard_in_the_song() {
    let device = SimulatedDevice::new();
    // Ten buffers.
    device.set_output_latency(1280);
    let mut harness = start(&device, &[(VERSE, 2), (CHORUS, 1), (VERSE, 1)]);
    assert_none_playing(&harness);
    click(&mut harness, "PLAY SONG");
    // Each pass of the Verse lasts 750 buffers and is heard ten later.
    play(&mut harness, &device, 755);
    assert_playing(&harness, "Verse", Some("1.4.4"));
    play(&mut harness, &device, 10);
    assert_playing(&harness, "Verse", Some("1.1.1"));
    // The Chorus is rendered from buffer 1500 on.
    play(&mut harness, &device, 740);
    assert_eq!(marked(&harness), [1]);
    assert_playing(&harness, "Verse", Some("1.4.4"));
    play(&mut harness, &device, 10);
    assert_eq!(marked(&harness), [2]);
    assert_playing(&harness, "Chorus", None);
    // The Verse again, from buffer 2062.5 on.
    play(&mut harness, &device, 565);
    assert_eq!(marked(&harness), [3]);
    assert_playing(&harness, "Verse", Some("1.1.1"));
    play(&mut harness, &device, 800);
    assert!(!plays(&harness), "the Song ended");
    assert_none_playing(&harness);

    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 100);
    assert_eq!(lit(&harness), ["Verse"]);
    press(&mut harness, Key::Space);
    assert!(!plays(&harness));
    assert_none_playing(&harness);
}

#[test]
fn issue_150_choosing_a_pattern_during_the_song_only_shows_or_hides_the_playhead() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1), (CHORUS, 1)]);
    click(&mut harness, "PLAY SONG");
    let mut played = play(&mut harness, &device, 200);
    assert_playing(&harness, "Verse", Some("1.2.1"));
    choose(&mut harness, "Chorus");
    assert_playing(&harness, "Verse", None);
    assert!(harness.query_by_label_contains(", next").is_none());
    choose(&mut harness, "Verse");
    assert_playing(&harness, "Verse", Some("1.2.1"));
    choose(&mut harness, "Chorus");
    played.extend(play(&mut harness, &device, 560));
    assert_playing(&harness, "Chorus", Some("1.1.1"));
    played.extend(play(&mut harness, &device, 1000));
    assert_eq!(onsets(&played), [0, 96_000, 120_000], "the Song goes on");
}

#[test]
fn issue_150_a_count_in_that_replaces_the_song_puts_the_led_and_the_playhead_out() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 2)]);
    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 200);
    assert_playing(&harness, "Verse", Some("1.2.1"));
    press(&mut harness, Key::Enter);
    play(&mut harness, &device, 100);
    assert_eq!(position(&harness), "COUNT-IN 4");
    assert_none_playing(&harness);
    play(&mut harness, &device, 700);
    assert_playing(&harness, "Verse", Some("1.1.2"));
}

#[test]
fn issue_150_the_led_and_the_playhead_stay_when_the_playing_entry_is_moved_or_removed() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(VERSE, 1), (CHORUS, 1)]);
    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 200);
    select(&mut harness, 1);
    click(&mut harness, "Move right");
    assert_eq!(marked(&harness), [2]);
    assert_playing(&harness, "Verse", Some("1.2.1"));
    click(&mut harness, "REMOVE");
    assert_eq!(marked(&harness), [0_usize; 0]);
    assert_playing(&harness, "Verse", Some("1.2.1"));
}

#[test]
fn issue_150_no_led_and_no_playhead_show_for_a_deleted_pattern_until_undo() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, &[(BREAK, 1), (VERSE, 1)]);
    choose(&mut harness, "Break");
    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 200);
    assert_playing(&harness, "Break", Some("1.2.1"));
    click(&mut harness, "DELETE");
    assert!(plays(&harness));
    assert_none_playing(&harness);
    // It gets the id of the deleted one.
    click(&mut harness, "NEW");
    let patterns = harness.state().project().patterns();
    let new = patterns.last().expect("a Project has Patterns");
    assert_eq!(new.id, BREAK);
    let name = new.name.clone();
    choose(&mut harness, &name);
    assert_none_playing(&harness);

    undo(&mut harness);
    undo(&mut harness);
    choose(&mut harness, "Break");
    assert_playing(&harness, "Break", Some("1.2.1"));
}

#[test]
fn issue_150_the_grid_turns_its_pages_with_the_playhead_in_the_song() {
    let device = SimulatedDevice::new();
    let (project, sources) = song_of(&[(VERSE, 2), (CHORUS, 1)]);
    let mut open = OpenProject::new(project);
    open.apply(Edit::SetPatternBars {
        pattern: VERSE,
        bars: Bars::new(4).expect("1 to 4 bars"),
    })
    .expect("the Pattern exists");
    let mut harness = start_app_with_project(&device, open.project().clone(), sources);
    harness
        .get_by_role_and_label(Role::RadioButton, "1/32")
        .click();
    harness.step();
    harness.step();
    let left = |harness: &Harness<'static, App>| harness.get_by_label("Grid").rect().left();
    let first_page = left(&harness);
    click(&mut harness, "PLAY SONG");
    // Into the fourth bar.
    play(&mut harness, &device, 2300);
    harness.step();
    assert_playing(&harness, "Verse", Some("4.1.3"));
    assert!(left(&harness) < first_page - 1000.0, "on the last page");
    // Into the next repeat.
    play(&mut harness, &device, 750);
    harness.step();
    assert_playing(&harness, "Verse", Some("1.1.3"));
    assert_eq!(left(&harness), first_page);
}

/// The Song strip while it plays, with the selected entry, a long name and many repeats.
#[test]
fn m2_song_strip_playing_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = song_of(&[(VERSE, 4), (CHORUS, 2), (VERSE, 99), (BREAK, 1)]);
    let mut open = OpenProject::new(project);
    open.apply(Edit::RenamePattern {
        pattern: BREAK,
        name: "Break with a long name".to_owned(),
    })
    .expect("the Pattern exists");
    let mut harness = start_app_with_project_rendered(&device, open.project().clone(), sources);
    select(&mut harness, 2);
    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 100);

    harness.snapshot("m2_song_strip_playing");
}

/// The Song plays the Chorus while the Grid shows the Verse: the LED of a Pattern that is not
/// the current one, and no playhead.
#[test]
fn m2_song_playing_other_pattern_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = song_of(&[(CHORUS, 2), (VERSE, 4)]);
    let mut harness = start_app_with_project_rendered(&device, project, sources);
    click(&mut harness, "PLAY SONG");
    play(&mut harness, &device, 100);

    harness.snapshot("m2_song_playing_other_pattern");
}
