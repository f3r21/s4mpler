//! Seam 4 of ADR-0010: the Play View's Pattern list (#135) in the app on a simulated device.
//! It plays at 48 kHz in buffers of 128 frames, so at 120 BPM a bar of 4/4 lasts 96 000
//! frames and one of 3/4 72 000; every other frame below follows from those by hand.

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, ProjectDialogs, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Bars, Channels, Chop, ContentHash, Edit, Hit, OpenProject, PadId, Pattern, PatternId,
    Project, Repeats, SongEntry, Source, SourceFrames, SourceId, Ticks, TimeSignature, Velocity,
};
use support::{
    SimulatedDevice, show_chop_view, show_play_view, start_app, start_app_with_dialogs,
    start_app_with_project, start_app_with_project_rendered,
};

const RATE: u32 = 48_000;
/// The Patterns of [`three_patterns`].
const VERSE: PatternId = PatternId(0);
const CHORUS: PatternId = PatternId(1);
const BREAK: PatternId = PatternId(2);

/// Verse, one bar of 4/4 with a Hit at 0; Chorus, one bar of 3/4 with Hits at 0 and on beat
/// 2; Break, two bars of 4/4 with Hits on beats 1 and 3 of the first. The Hits play Pad A1,
/// whose Chop is 50 frames at 0.5.
fn three_patterns() -> (OpenProject, SourceAudio) {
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
        Edit::SetPatternBars {
            pattern: BREAK,
            bars: Bars::new(2).expect("in range"),
        },
        hit(VERSE, 0),
        hit(CHORUS, 0),
        hit(CHORUS, 960),
        hit(BREAK, 0),
        hit(BREAK, 1920),
    ] {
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

fn redo(harness: &mut Harness<'static, App>) {
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
}

fn click(harness: &mut Harness<'static, App>, name: &str) {
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run();
}

/// Clicks the Pattern called `name` in the list.
fn choose(harness: &mut Harness<'static, App>, name: &str) {
    let name = format!(", {name}, ");
    harness
        .get_by(|node| {
            node.role() == Role::ListItem && node.label().is_some_and(|label| label.contains(&name))
        })
        .click();
    harness.run();
}

fn type_text(harness: &mut Harness<'static, App>, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run();
}

/// The accessible names of the Patterns in the list, in order, the current one starred.
fn list(harness: &Harness<'static, App>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListItem)
        .map(|node| {
            let node = node.accesskit_node();
            let star = if node.toggled() == Some(Toggled::True) {
                "*"
            } else {
                ""
            };
            format!("{star}{}", node.label().expect("an item has a name"))
        })
        .collect()
}

fn names(harness: &Harness<'static, App>) -> Vec<String> {
    let patterns = harness.state().project().patterns().iter();
    patterns.map(|pattern| pattern.name.clone()).collect()
}

/// Lets `buffers` buffers of the device play, the app following each.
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

fn position(harness: &Harness<'static, App>) -> String {
    let position = harness.get_by_label("Position").accesskit_node().value();
    position.expect("a Readout has a value")
}

#[test]
fn m2_ac_01_m2_ac_20_new_adds_an_empty_bar_of_4_4_after_the_last_pattern() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    harness.get_by_label("3 / 99");
    let before = harness.state().project().clone();

    click(&mut harness, "NEW");
    let after = harness.state().project().clone();
    let new: &Pattern = after.patterns().last().expect("a Pattern");
    assert_eq!((new.bars.get(), new.hits.len()), (1, 0));
    assert_eq!(new.time_signature, TimeSignature::FourFour);
    assert_eq!(new.swing.amount.get(), 50);
    assert_eq!(
        list(&harness),
        [
            "Pattern 01, Verse, 1 BAR · 4/4",
            "Pattern 02, Chorus, 1 BAR · 3/4",
            "Pattern 03, Break, 2 BARS · 4/4",
            "*Pattern 04, Pattern 1, 1 BAR · 4/4",
        ],
        "the new one is current"
    );
    harness.get_by_label("4 / 99");

    undo(&mut harness);
    assert_eq!(harness.state().project(), &before);
    assert_eq!(
        list(&harness)[2],
        "*Pattern 03, Break, 2 BARS · 4/4",
        "the last one takes the place of the one undone"
    );
    redo(&mut harness);
    assert_eq!(harness.state().project(), &after);
}

#[test]
fn m2_ac_01_a_project_with_99_patterns_takes_no_other_and_says_so() {
    let device = SimulatedDevice::new();
    let (mut project, sources) = three_patterns();
    for _ in 4..=99 {
        project
            .apply(Edit::CreatePattern)
            .expect("up to 99 Patterns");
    }
    let mut harness = start(&device, (project, sources));
    let message = "A Project holds at most 99 Patterns.";
    for name in ["NEW", "DUPLICATE"] {
        assert!(harness.query_by_label(message).is_none());
        click(&mut harness, name);
        harness.get_by_label(message);
        assert_eq!(names(&harness).len(), 99);
        // The keys come back after a few seconds.
        assert!(harness.query_by_label("⌘Z UNDO").is_none());
        for _ in 0..(6 * 60 + 2) {
            harness.step();
        }
        harness.get_by_label("⌘Z UNDO");
    }
}

/// As in `design/screens/m2/play-view.png`.
#[test]
fn the_buttons_sit_right_under_a_short_list() {
    let device = SimulatedDevice::new();
    let harness = start(&device, three_patterns());
    let last = harness
        .get_by_label("Pattern 03, Break, 2 BARS · 4/4")
        .rect();
    let new = harness.get_by_role_and_label(Role::Button, "NEW").rect();
    assert_eq!((new.left(), new.top() - last.bottom()), (last.left(), 8.0));
    let pad = harness.get_by_label_contains("Pad A1, ").rect();
    assert_eq!(pad.left() - last.right(), 16.0, "the gap to the Pads");
}

/// The list scrolls: the buttons stay in the window, and a new Pattern comes into view.
#[test]
fn a_long_list_scrolls_to_a_new_pattern_and_keeps_its_buttons_in_the_window() {
    let device = SimulatedDevice::new();
    let (mut project, sources) = three_patterns();
    for _ in 4..=40 {
        project
            .apply(Edit::CreatePattern)
            .expect("up to 99 Patterns");
    }
    let mut harness = start(&device, (project, sources));
    let header = harness.get_by_label("PATTERNS").rect();
    let buttons = harness.get_by_role_and_label(Role::Button, "NEW").rect();
    let delete = harness.get_by_role_and_label(Role::Button, "DELETE").rect();
    let status = harness.get_by_label("⌘Z UNDO").rect();
    assert!(delete.bottom() < status.top());

    let visible = |harness: &Harness<'static, App>, number: &str| {
        let item = harness
            .get_by(|node| {
                node.role() == Role::ListItem
                    && node.label().is_some_and(|label| label.starts_with(number))
            })
            .rect();
        item.top() >= header.bottom() && item.bottom() <= buttons.top()
    };
    assert!(visible(&harness, "Pattern 01"));
    assert!(!visible(&harness, "Pattern 40"));
    click(&mut harness, "NEW");
    harness.run();
    assert!(visible(&harness, "Pattern 41"));
}

#[test]
fn m2_ac_20_duplicate_copies_the_current_pattern_after_the_last_one() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    let before = harness.state().project().clone();

    choose(&mut harness, "Chorus");
    click(&mut harness, "DUPLICATE");
    assert_eq!(names(&harness), ["Verse", "Chorus", "Break", "Chorus copy"]);
    let after = harness.state().project().clone();
    let copy = after.patterns().last().expect("a Pattern");
    let chorus = after.pattern(CHORUS).expect("still there");
    assert_eq!(
        (copy.time_signature, &copy.hits),
        (chorus.time_signature, &chorus.hits)
    );
    assert_eq!(
        list(&harness)[3],
        "*Pattern 04, Chorus copy, 1 BAR · 3/4",
        "the copy is current"
    );

    undo(&mut harness);
    assert_eq!(harness.state().project(), &before);
    redo(&mut harness);
    assert_eq!(harness.state().project(), &after);
}

#[test]
fn m2_ac_20_rename_edits_the_name_in_place() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    let before = harness.state().project().clone();
    let field = |harness: &Harness<'static, App>| harness.query_by_label("Pattern name").is_some();

    choose(&mut harness, "Chorus");
    click(&mut harness, "RENAME");
    assert!(field(&harness));
    // It covers the name, whose line of 16 starts 8 below the top of the row.
    let row = harness
        .get_by_label("Pattern 02, Chorus, 1 BAR · 3/4")
        .rect();
    let typed = harness.get_by_label("Pattern name").rect();
    assert_eq!(typed.center().y - row.top(), 16.0);
    // The whole name is selected, so typing replaces it; keys type and play nothing.
    press(&mut harness, Key::M);
    press(&mut harness, Key::Space);
    type_text(&mut harness, " Hook ");
    harness.get_by_label("PLAY, Space");
    press(&mut harness, Key::Enter);
    assert!(!field(&harness));
    assert_eq!(names(&harness), ["Verse", "Hook", "Break"]);
    let after = harness.state().project().clone();

    undo(&mut harness);
    assert_eq!(harness.state().project(), &before);
    redo(&mut harness);
    assert_eq!(harness.state().project(), &after);

    // Esc cancels.
    click(&mut harness, "RENAME");
    type_text(&mut harness, "Bridge");
    press(&mut harness, Key::Escape);
    assert!(!field(&harness));
    assert_eq!(harness.state().project(), &after);

    // An empty name is not confirmed; a corrected one is, by Tab.
    click(&mut harness, "RENAME");
    type_text(&mut harness, "  ");
    press(&mut harness, Key::Enter);
    assert!(field(&harness), "an empty name is no name");
    type_text(&mut harness, "Drop");
    press(&mut harness, Key::Tab);
    assert!(!field(&harness));
    assert_eq!(names(&harness), ["Verse", "Drop", "Break"]);

    // The same name is no edit.
    let renamed = harness.state().project().clone();
    click(&mut harness, "RENAME");
    press(&mut harness, Key::Enter);
    undo(&mut harness);
    assert_eq!(harness.state().project(), &after);
    redo(&mut harness);
    assert_eq!(harness.state().project(), &renamed);
}

#[test]
fn the_pattern_list_works_with_the_keyboard_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    let item = "Pattern 02, Chorus, 1 BAR · 3/4";
    harness.get_by_label(item).focus();
    harness.run();
    press(&mut harness, Key::Enter);
    assert_eq!(list(&harness)[1], format!("*{item}"));
    harness.get_by_label("PLAY, Space");

    harness
        .get_by_role_and_label(Role::Button, "RENAME")
        .focus();
    harness.run();
    press(&mut harness, Key::Space);
    type_text(&mut harness, "Hook");
    press(&mut harness, Key::Enter);
    assert_eq!(names(&harness), ["Verse", "Hook", "Break"]);
    let item = harness.get_by_label("Pattern 02, Hook, 1 BAR · 3/4");
    assert!(item.is_focused(), "the focus goes back to the Pattern");
}

#[test]
fn m2_ac_20_delete_removes_the_pattern_and_its_song_entries_in_one_edit() {
    let device = SimulatedDevice::new();
    let (mut project, sources) = three_patterns();
    for pattern in [CHORUS, VERSE, CHORUS, BREAK] {
        project
            .apply(Edit::AddSongEntry(SongEntry {
                pattern,
                repeats: Repeats::default(),
            }))
            .expect("the Pattern exists");
    }
    let mut harness = start(&device, (project, sources));
    let before = harness.state().project().clone();

    choose(&mut harness, "Chorus");
    click(&mut harness, "DELETE");
    harness.get_by_label("Pattern 02 deleted with its 2 Song Entries. ⌘Z restores it.");
    let song = |harness: &Harness<'static, App>| -> Vec<PatternId> {
        let song = harness.state().project().song().iter();
        song.map(|entry| entry.pattern).collect()
    };
    assert_eq!(song(&harness), [VERSE, BREAK]);
    assert_eq!(
        list(&harness),
        [
            "Pattern 01, Verse, 1 BAR · 4/4",
            "*Pattern 02, Break, 2 BARS · 4/4",
        ]
    );
    let after = harness.state().project().clone();
    undo(&mut harness);
    assert_eq!(harness.state().project(), &before);
    assert!(
        harness.query_by_label_contains("deleted").is_none(),
        "the message goes with the edit"
    );
    redo(&mut harness);
    assert_eq!(harness.state().project(), &after);

    click(&mut harness, "DELETE");
    harness.get_by_label("Pattern 02 deleted with its 1 Song Entry. ⌘Z restores it.");
    assert_eq!(list(&harness), ["*Pattern 01, Verse, 1 BAR · 4/4"]);
    click(&mut harness, "DELETE");
    harness.get_by_label("The last Pattern can't be deleted: a Project always has one.");
    assert_eq!(names(&harness), ["Verse"]);
}

#[test]
fn m2_ac_14_a_pattern_chosen_while_one_plays_starts_at_the_end_of_the_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    // 749 buffers: 95 872 of the 96 000 frames of the first pass.
    let mut played = play(&mut harness, &device, 100);
    assert_eq!(
        list(&harness)[0],
        "*Pattern 01, Verse, 1 BAR · 4/4, playing"
    );

    // The last one chosen starts.
    choose(&mut harness, "Break");
    let before = position(&harness);
    choose(&mut harness, "Chorus");
    assert_eq!(position(&harness), before, "Position goes on");
    let waiting = [
        "*Pattern 01, Verse, 1 BAR · 4/4, playing",
        "Pattern 02, Chorus, 1 BAR · 3/4, next",
        "Pattern 03, Break, 2 BARS · 4/4",
    ];
    let message = "Pattern 02 starts at the end of this pass.";
    played.extend(play(&mut harness, &device, 649));
    assert_eq!(list(&harness), waiting);
    harness.get_by_label(message);
    assert_eq!(position(&harness), "1.4.4");

    // The buffer with the first frame of the Chorus, and the one after it.
    played.extend(play(&mut harness, &device, 2));
    harness.run();
    assert_eq!(
        list(&harness),
        [
            "Pattern 01, Verse, 1 BAR · 4/4",
            "*Pattern 02, Chorus, 1 BAR · 3/4, playing",
            "Pattern 03, Break, 2 BARS · 4/4",
        ]
    );
    assert!(harness.query_by_label(message).is_none());

    played.extend(play(&mut harness, &device, 900));
    assert_eq!(
        onsets(&played),
        [0, 96_000, 120_000, 168_000, 192_000],
        "the Chorus starts where the Verse ends, and loops"
    );
}

/// Position counts in the pass that sounds, two bars, not in the one bar that comes next.
#[test]
fn position_stays_with_the_playing_pattern_until_the_next_one_starts() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    choose(&mut harness, "Break");
    press(&mut harness, Key::Space);
    // Two bars last 1500 buffers: stop one short of their end.
    play(&mut harness, &device, 10);
    choose(&mut harness, "Chorus");
    play(&mut harness, &device, 1489);
    assert_eq!(position(&harness), "2.4.4");
    assert_eq!(list(&harness)[1], "Pattern 02, Chorus, 1 BAR · 3/4, next");
    play(&mut harness, &device, 2);
    assert_eq!(position(&harness), "1.1.1");
    assert_eq!(
        list(&harness)[1],
        "*Pattern 02, Chorus, 1 BAR · 3/4, playing"
    );
}

#[test]
fn choosing_the_playing_pattern_again_keeps_it_playing() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    let mut played = play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    choose(&mut harness, "Verse");
    assert!(
        harness
            .query_by_label_contains("end of this pass")
            .is_none()
    );
    played.extend(play(&mut harness, &device, 1500));
    assert_eq!(onsets(&played), [0, 96_000, 192_000]);
    assert_eq!(
        list(&harness)[0],
        "*Pattern 01, Verse, 1 BAR · 4/4, playing"
    );
}

#[test]
fn stopping_makes_the_pattern_due_next_current() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    press(&mut harness, Key::Space);
    assert_eq!(
        list(&harness),
        [
            "Pattern 01, Verse, 1 BAR · 4/4",
            "*Pattern 02, Chorus, 1 BAR · 3/4",
            "Pattern 03, Break, 2 BARS · 4/4",
        ]
    );
    play(&mut harness, &device, 10);

    press(&mut harness, Key::Space);
    assert_eq!(
        onsets(&play(&mut harness, &device, 600)),
        [0, 24_000, 72_000],
        "Play plays it"
    );
}

#[test]
fn new_and_duplicate_leave_the_playing_pattern_alone() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    let mut played = play(&mut harness, &device, 100);
    click(&mut harness, "NEW");
    click(&mut harness, "DUPLICATE");
    assert_eq!(
        names(&harness),
        ["Verse", "Chorus", "Break", "Pattern 1", "Verse copy"]
    );
    played.extend(play(&mut harness, &device, 700));
    assert_eq!(onsets(&played), [0, 96_000]);
    assert_eq!(
        list(&harness)[0],
        "*Pattern 01, Verse, 1 BAR · 4/4, playing"
    );

    // The copy starts though it sounds the same, and undoing it takes it out of the queue.
    choose(&mut harness, "Verse copy");
    assert_eq!(
        list(&harness)[4],
        "Pattern 05, Verse copy, 1 BAR · 4/4, next"
    );
    undo(&mut harness);
    assert!(!list(&harness).iter().any(|item| item.ends_with(", next")));
    redo(&mut harness);
    choose(&mut harness, "Verse copy");
    play(&mut harness, &device, 800);
    assert_eq!(
        list(&harness)[4],
        "*Pattern 05, Verse copy, 1 BAR · 4/4, playing"
    );
}

#[test]
fn deleting_the_playing_pattern_plays_the_one_in_its_place_from_the_next_pass() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    let mut played = play(&mut harness, &device, 100);
    click(&mut harness, "DELETE");
    let replaced = [
        "*Pattern 01, Chorus, 1 BAR · 3/4, next",
        "Pattern 02, Break, 2 BARS · 4/4",
    ];
    assert_eq!(list(&harness), replaced);

    // Undone in the same pass, it plays on as if nothing happened.
    undo(&mut harness);
    assert_eq!(
        list(&harness),
        [
            "*Pattern 01, Verse, 1 BAR · 4/4, playing",
            "Pattern 02, Chorus, 1 BAR · 3/4",
            "Pattern 03, Break, 2 BARS · 4/4",
        ]
    );
    redo(&mut harness);
    assert_eq!(list(&harness), replaced);

    played.extend(play(&mut harness, &device, 800));
    assert_eq!(onsets(&played), [0, 96_000]);
    assert_eq!(
        list(&harness)[0],
        "*Pattern 01, Chorus, 1 BAR · 3/4, playing"
    );
}

/// A new Pattern gets the id of a deleted one that had the highest: it is another Pattern.
#[test]
fn a_new_pattern_is_not_taken_for_the_deleted_one_that_still_plays() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    choose(&mut harness, "Break");
    press(&mut harness, Key::Space);
    play(&mut harness, &device, 100);
    click(&mut harness, "DELETE");
    click(&mut harness, "NEW");
    let expected = [
        "Pattern 01, Verse, 1 BAR · 4/4",
        "*Pattern 02, Chorus, 1 BAR · 3/4, next",
        "Pattern 03, Pattern 1, 1 BAR · 4/4",
    ];
    assert_eq!(list(&harness), expected);
    undo(&mut harness);
    redo(&mut harness);
    assert_eq!(list(&harness), expected);
    choose(&mut harness, "Pattern 1");
    assert_eq!(
        list(&harness)[2],
        "Pattern 03, Pattern 1, 1 BAR · 4/4, next"
    );
}

#[test]
fn undoing_the_deletion_of_the_playing_pattern_keeps_the_one_chosen_next() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    let mut played = play(&mut harness, &device, 100);
    choose(&mut harness, "Break");
    click(&mut harness, "DELETE");
    assert_eq!(list(&harness)[1], "*Pattern 02, Break, 2 BARS · 4/4, next");
    undo(&mut harness);
    assert_eq!(
        list(&harness),
        [
            "*Pattern 01, Verse, 1 BAR · 4/4, playing",
            "Pattern 02, Chorus, 1 BAR · 3/4",
            "Pattern 03, Break, 2 BARS · 4/4, next",
        ]
    );
    played.extend(play(&mut harness, &device, 1200));
    assert_eq!(onsets(&played), [0, 96_000, 144_000]);
}

/// The engine renders a Pattern before it is heard. Another one chosen in between waits for
/// the end of the pass that is about to be heard.
#[test]
fn m2_ac_14_a_pattern_chosen_as_the_queued_one_starts_waits_for_its_pass() {
    let device = SimulatedDevice::new();
    // Ten buffers.
    device.set_output_latency(1280);
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    let mut played = play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    played.extend(play(&mut harness, &device, 655));
    assert_eq!(onsets(&played), [0, 96_000], "the Chorus is rendered");
    assert_eq!(
        list(&harness)[1],
        "Pattern 02, Chorus, 1 BAR · 3/4, next",
        "but not heard"
    );
    assert_eq!(position(&harness), "1.4.4");

    choose(&mut harness, "Break");
    played.extend(play(&mut harness, &device, 20));
    assert_eq!(
        list(&harness),
        [
            "Pattern 01, Verse, 1 BAR · 4/4",
            "*Pattern 02, Chorus, 1 BAR · 3/4, playing",
            "Pattern 03, Break, 2 BARS · 4/4, next",
        ]
    );
    // The Chorus ends at 168 000, the Break's second Hit is 48 000 later.
    played.extend(play(&mut harness, &device, 1000));
    assert_eq!(onsets(&played), [0, 96_000, 120_000, 168_000, 216_000]);
    assert_eq!(
        list(&harness)[2],
        "*Pattern 03, Break, 2 BARS · 4/4, playing"
    );
}

#[test]
fn the_chop_view_sees_the_queued_pattern_start() {
    let device = SimulatedDevice::new();
    let mut harness = start(&device, three_patterns());
    press(&mut harness, Key::Space);
    play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");
    show_chop_view(&mut harness);
    harness.get_by_label("Pattern 02 starts at the end of this pass.");
    let delay = harness
        .output()
        .viewport_output
        .values()
        .map(|viewport| viewport.repaint_delay)
        .min();
    assert!(
        delay.is_some_and(|delay| delay <= Duration::from_millis(16)),
        "a frame comes without any input: {delay:?}"
    );
    play(&mut harness, &device, 700);
    harness.get_by_label("⌘Z UNDO");
}

/// Which Pattern is current is not saved: New and Open… start on the first one.
#[test]
fn a_project_opens_on_its_first_pattern() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Patterns.s4mpler");
    let (project, _) = three_patterns();
    // Without its Source, whose file this test doesn't write.
    let mut patterns = OpenProject::new(Project::new());
    for pattern in &project.project().patterns()[1..] {
        patterns.apply(Edit::CreatePattern).expect("room for it");
        let rename = Edit::RenamePattern {
            pattern: pattern.id,
            name: pattern.name.clone(),
        };
        patterns.apply(rename).expect("the Pattern exists");
    }
    patterns.save(&target).expect("the Project is saved");

    let device = SimulatedDevice::new();
    let asked = Rc::new(RefCell::new(0));
    let asks = Rc::clone(&asked);
    let mut harness = start_app_with_dialogs(
        &device,
        &temp.path().join("Untitled"),
        Vec::new(),
        move |_| ProjectDialogs {
            pick_project: Box::new(move || {
                *asks.borrow_mut() += 1;
                Some(target.clone())
            }),
            offer_restore: Box::new(|_| false),
            ..ProjectDialogs::default()
        },
        Box::new(|_| Ok(())),
    );
    for opened in 1..=2 {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
        harness.run();
        assert_eq!(*asked.borrow(), opened);
        show_play_view(&mut harness);
        assert_eq!(list(&harness)[0], "*Pattern 01, Pattern 1, 1 BAR · 4/4");
        // Choosing a Pattern is no change to save: the second Open… asks nothing.
        choose(&mut harness, "Break");
        assert_eq!(list(&harness)[2], "*Pattern 03, Break, 1 BAR · 4/4");
    }
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    show_play_view(&mut harness);
    assert_eq!(list(&harness), ["*Pattern 01, Pattern 1, 1 BAR · 4/4"]);
}

#[test]
fn a_message_shows_where_the_keys_are_and_undo_takes_it_away() {
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);
    click(&mut harness, "NEW");
    click(&mut harness, "DELETE");
    harness.get_by_label("Pattern 02 deleted. ⌘Z restores it.");
    undo(&mut harness);
    harness.get_by_label("⌘Z UNDO");
}

/// The Pattern list while one Pattern plays and another is queued.
#[test]
fn m2_pattern_list_queued_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let (project, sources) = three_patterns();
    let mut harness = start_app_with_project_rendered(&device, project.project().clone(), sources);
    press(&mut harness, Key::Space);
    play(&mut harness, &device, 100);
    choose(&mut harness, "Chorus");

    harness.snapshot("m2_pattern_list_queued");
}
