//! Seam 4 of ADR-0010: Overdub, the Count-in and Quantize (#134) in the app on a simulated
//! device. It plays at 48 kHz in buffers of 128 frames, so at 120 BPM a quarter note, 960 ticks,
//! lasts 24 000 frames, a tick 25 frames and a bar of 4/4 96 000, 750 buffers. A press is heard
//! at the first frame of the buffer after it, so every frame a key goes down at is a multiple of
//! 128; the ticks below follow from those by hand.

mod support;

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{self, Event, Key, Modifiers, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Bars, Channels, Chop, ContentHash, Edit, Hit, OpenProject, PadId, PadSettings, PatternId,
    Project, Repeats, SongEntry, Source, SourceFrames, SourceId, Ticks, TimeSignature, TriggerMode,
    Velocity, VoiceMode, Volume,
};
use support::{
    BUFFER_FRAMES, SimulatedDevice, show_chop_view, start_app_with_project,
    start_app_with_project_rendered,
};

const RATE: u32 = 48_000;
/// The frames of a bar of 4/4, and of its Count-in.
const BAR: usize = 96_000;
/// The current Pattern: the first one of a new Project.
const PATTERN: PatternId = PatternId(0);
/// A second one, where a test creates it.
const OTHER: PatternId = PatternId(1);

fn a(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("test Pads are 1 to 16")
}

/// Adds a Hit of `pad` at `tick` of `pattern`, at full velocity and one 1/16 Step long.
fn add_hit(pattern: PatternId, pad: PadId, tick: u32) -> Edit {
    Edit::AddHit {
        pattern,
        hit: Hit {
            tick: Ticks(tick),
            pad,
            velocity: Velocity::new(127).expect("in range"),
            length: Ticks(240),
        },
    }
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

fn silent_metronome() -> Edit {
    Edit::SetMetronomeVolume(Volume::new(f32::NEG_INFINITY).expect("in range"))
}

/// A Project with a Chop of `frames` frames at level 0.5 on Pad A1, after `edits`.
fn project(frames: usize, edits: Vec<Edit>) -> (Project, SourceAudio) {
    let id = SourceId(0);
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
    let mut project = OpenProject::new(Project::new());
    for edit in [source, chop].into_iter().chain(edits) {
        project.apply(edit).expect("the edit fits the new Project");
    }
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), vec![[0.5; 2]; frames]);
    (project.project().clone(), SourceAudio::from([(id, audio)]))
}

/// The app being played, with what its device played since the last key of the transport that
/// started playback.
struct Take {
    harness: Harness<'static, App>,
    device: SimulatedDevice,
    played: Vec<f32>,
}

impl Take {
    /// The app with a Chop of 50 frames on Pad A1 and `edits`, stopped, with a silent Metronome.
    fn new(mut edits: Vec<Edit>) -> Self {
        edits.push(silent_metronome());
        Self::of(project(50, edits))
    }

    fn of(project: (Project, SourceAudio)) -> Self {
        Self::on(SimulatedDevice::new(), project)
    }

    fn on(device: SimulatedDevice, (project, sources): (Project, SourceAudio)) -> Self {
        Self {
            harness: start_app_with_project(&device, project, sources),
            device,
            played: Vec::new(),
        }
    }

    /// Presses the key that starts playback: frame 0 is the first one after it.
    fn start(&mut self, key: Key) {
        self.tap(key);
        self.played.clear();
    }

    /// Presses and releases `key`. A few frames are enough for its events; playback keeps
    /// `Harness::run` from ending.
    fn tap(&mut self, key: Key) {
        self.harness.key_press(key);
        self.frames();
    }

    fn down(&mut self, key: Key) {
        self.harness.key_down(key);
        self.frames();
    }

    fn up(&mut self, key: Key) {
        self.harness.key_up(key);
        self.frames();
    }

    fn command(&mut self, modifiers: Modifiers, key: Key) {
        self.harness.key_press_modifiers(modifiers, key);
        self.frames();
    }

    fn undo(&mut self) {
        self.command(Modifiers::COMMAND, Key::Z);
    }

    fn redo(&mut self) {
        self.command(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    }

    fn frames(&mut self) {
        for _ in 0..4 {
            self.harness.step();
        }
    }

    /// One buffer, without a frame of the app.
    fn buffer(&mut self) {
        let buffer = self.device.render_buffer();
        self.played.extend(buffer.iter().map(|[left, _]| *left));
    }

    /// Plays to frame `frame`, the start of a buffer, the app following each buffer.
    fn play_to(&mut self, frame: usize) {
        assert_eq!(frame % BUFFER_FRAMES, 0, "{frame} starts a buffer");
        while self.played.len() < frame {
            self.buffer();
            self.harness.step();
        }
        assert_eq!(self.played.len(), frame, "already past it");
    }

    /// Plays Pad key `key` at `frame` and releases it a buffer later.
    fn play_pad(&mut self, frame: usize, key: Key) {
        self.hold_pad([frame, frame + BUFFER_FRAMES], key);
    }

    /// Holds Pad key `key` between two frames.
    fn hold_pad(&mut self, [from, to]: [usize; 2], key: Key) {
        self.play_to(from);
        self.down(key);
        self.play_to(to);
        self.up(key);
        self.play_to(to + BUFFER_FRAMES);
    }

    /// The Hits of `pattern` as Pad, tick and length.
    fn hits_of(&self, pattern: PatternId) -> Vec<(PadId, u32, u32)> {
        let project = self.harness.state().project();
        let pattern = project.pattern(pattern).expect("the Pattern exists");
        let hits = pattern.hits.iter();
        hits.map(|hit| (hit.pad, hit.tick.0, hit.length.0))
            .collect()
    }

    fn hits(&self) -> Vec<(PadId, u32, u32)> {
        self.hits_of(PATTERN)
    }

    /// The frames at which the output starts to sound after silence.
    fn onsets(&self) -> Vec<usize> {
        let silent = |frame: usize| self.played[frame] == 0.0;
        (0..self.played.len())
            .filter(|&frame| !silent(frame) && (frame == 0 || silent(frame - 1)))
            .collect()
    }

    fn position(&self) -> String {
        let position = self.harness.get_by_label("Position").accesskit_node();
        position.value().expect("a Readout has a value")
    }

    fn overdub_on(&self) -> bool {
        let toggle = self.harness.get_by_label("OVERDUB, Return");
        toggle.accesskit_node().toggled() == Some(Toggled::True)
    }

    fn plays(&self) -> bool {
        self.harness.query_by_label("STOP, Space").is_some()
    }

    /// Clicks Step `step`, from 0, of the row of Pad A1 in the Grid, where the Pattern has `steps` Steps.
    fn click_step(&mut self, step: usize, steps: usize) {
        let grid = self.harness.get_by_label("Grid").rect();
        let row = self.harness.get_by_label("Row A1").rect();
        let x = grid.left() + grid.width() * (step as f32 + 0.5) / steps as f32;
        let pos = pos2(x, row.center().y);
        self.harness.event(Event::PointerMoved(pos));
        for pressed in [true, false] {
            self.harness.event(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        self.frames();
    }

    /// Chooses option `label` of the group named `group`.
    fn choose(&mut self, group: &str, label: &str) {
        self.harness
            .get_by_label(group)
            .get_by_role_and_label(Role::RadioButton, label)
            .click();
        self.frames();
    }

    /// Clicks the Pattern `number` in the list.
    fn choose_pattern(&mut self, number: &str) {
        self.harness
            .get_by(|node| {
                node.role() == Role::ListItem
                    && node.label().is_some_and(|label| label.starts_with(number))
            })
            .click();
        self.frames();
    }
}

#[test]
fn m2_ac_04_return_plays_one_bar_of_metronome_then_the_pattern_and_records() {
    let mut take = Take::of(project(50, vec![add_hit(PATTERN, a(1), 0)]));
    assert_eq!(take.position(), "1.1.1");
    assert!(!take.overdub_on());

    take.start(Key::Enter);
    assert!(take.plays() && take.overdub_on());
    // Between the beats at 0, 24 000, 48 000 and 72 000.
    for (frame, left) in [(0, 4), (12_800, 4), (25_600, 3), (51_200, 2), (76_800, 1)] {
        take.play_to(frame);
        assert_eq!(take.position(), format!("COUNT-IN {left}"), "frame {frame}");
    }
    // A Step of 1/16 lasts 6000 frames.
    for (frame, position) in [(BAR + 1280, "1.1.1"), (BAR + 7680, "1.1.2")] {
        take.play_to(frame);
        assert_eq!(take.position(), position, "frame {frame}");
    }
    // 12 032 frames into the Pattern: tick 481.28.
    take.play_pad(BAR + 12_032, Key::Num3);
    assert_eq!(take.hits(), [(a(1), 0, 240), (a(3), 480, 240)]);
    take.play_to(2 * BAR);

    // The Metronome is off: it clicks on the four beats of the Count-in only. Only the Hit
    // sounds at the start of the Pattern.
    let sounds = |from: usize, to: usize| take.played[from..to].iter().any(|&s| s != 0.0);
    for beat in [0, 24_000, 48_000, 72_000] {
        assert!(sounds(beat, beat + 50), "a click at {beat}");
        assert!(!sounds(beat + 12_000, beat + 24_000), "silence after it");
    }
    // At velocity 127 the Chop plays as it is.
    assert_eq!(take.played[BAR..BAR + 50], [0.5; 50]);
    assert!(!sounds(BAR + 50, 2 * BAR), "no click in the Pattern");
}

/// 6/8 has six beats of 12 000 frames: a bar of 72 000.
#[test]
fn the_count_in_counts_the_beats_of_the_time_signature_by_the_devices_clock() {
    let mut take = Take::new(vec![Edit::SetTimeSignature {
        pattern: PATTERN,
        time_signature: TimeSignature::SixEight,
    }]);
    take.device.set_output_latency(4_800);
    take.start(Key::Enter);
    // Beats start to be heard 4800 frames after they are rendered.
    for (frame, shown) in [
        (0, "COUNT-IN 6"),
        (14_080, "COUNT-IN 6"),
        (19_200, "COUNT-IN 5"),
        (74_240, "COUNT-IN 1"),
        (79_360, "1.1.1"),
    ] {
        take.play_to(frame);
        assert_eq!(take.position(), shown, "frame {frame}");
    }
}

#[test]
fn m2_ac_05_m2_ac_06_presses_around_the_step_boundaries_move_to_the_nearest_step() {
    let mut take = Take::new(vec![
        add_hit(PATTERN, a(2), 100),
        add_hit(PATTERN, a(1), 480),
    ]);
    take.start(Key::Enter);
    // The middle of the first Step is at 3000 frames, tick 120, the next ones 6000 on.
    take.play_pad(BAR + 2_944, Key::Num1); // Tick 117.76.
    assert_eq!(take.hits()[0], (a(1), 0, 240), "in the Pattern at once");
    take.harness.get_by_label("Hit A1 1.1.1");
    take.play_pad(BAR + 9_088, Key::Num3); // Tick 363.52.
    take.play_pad(BAR + 14_976, Key::Num4); // Tick 599.04.
    take.play_pad(BAR + 15_232, Key::Num4); // Tick 609.28.
    let recorded = [
        (a(1), 0, 240),
        (a(2), 100, 240),
        (a(1), 480, 240),
        (a(3), 480, 240),
        (a(4), 480, 240),
        (a(4), 720, 240),
    ];
    assert_eq!(take.hits(), recorded);
    // Recorded onto a Hit of the same Pad, at tick 480 of the next pass: that one stays.
    take.play_pad(2 * BAR + 12_032, Key::Num1);
    assert_eq!(take.hits(), recorded);
    // As loud as it was played: velocity 100.
    let project = take.harness.state().project();
    assert_eq!(project.patterns()[0].hits[0].velocity.get(), 100);

    take.choose("Quantize", "1/4");
    // Tick 1448.96: nearer to beat 3, at 1920, than to beat 2, at 960.
    take.play_pad(2 * BAR + 36_224, Key::Num3);
    assert!(take.hits().contains(&(a(3), 1920, 960)));
}

#[test]
fn m2_ac_07_without_quantize_a_hit_is_stored_at_the_tick_of_its_press() {
    let mut take = Take::new(Vec::new());
    take.choose("Quantize", "OFF");
    take.start(Key::Enter);
    // In the last half Step of the Count-in: played, not recorded.
    take.play_pad(BAR - 2_944, Key::Num1);
    assert_eq!(take.hits(), []);
    take.play_pad(BAR + 2_944, Key::Num1); // Tick 117.76.
    take.play_pad(BAR + 9_088, Key::Num1); // Tick 363.52.
    take.play_pad(BAR + 14_976, Key::Num1); // Tick 599.04.
    assert_eq!(
        take.hits(),
        [(a(1), 118, 240), (a(1), 364, 240), (a(1), 599, 240)]
    );
}

#[test]
fn m2_ac_08_a_gate_pads_hit_stores_how_long_its_key_was_held() {
    let mut take = Take::new(vec![gate(2)]);
    take.start(Key::Enter);
    take.play_to(BAR + 6_016); // Tick 240.64.
    take.down(Key::Num2);
    take.play_to(BAR + 6_016 + 14_976);
    assert_eq!(take.hits(), [], "recorded when it is released");
    take.up(Key::Num2);
    take.play_to(BAR + 6_016 + 14_976 + 128);
    // Held for 599.04 ticks, 2.496 Steps.
    assert_eq!(take.hits(), [(a(2), 240, 480)]);
    // For 604.16 ticks, 2.517 Steps.
    take.hold_pad([BAR + 30_080, BAR + 30_080 + 15_104], Key::Num2);
    // For 5.12 ticks.
    take.play_pad(BAR + 60_032, Key::Num2);
    // Across the loop point, from tick 3604.48 for 614.4 ticks, 2.56 Steps.
    take.hold_pad([BAR + 90_112, BAR + 90_112 + 15_360], Key::Num2);
    let quantized = [
        (a(2), 240, 480),
        (a(2), 1200, 720),
        (a(2), 2400, 240),
        (a(2), 3600, 720),
    ];
    assert_eq!(take.hits(), quantized);

    take.choose("Quantize", "OFF");
    take.hold_pad([2 * BAR + 48_000, 2 * BAR + 48_000 + 14_976], Key::Num2);
    assert!(take.hits().contains(&(a(2), 1920, 599)));
}

/// The Trigger Mode and the Quantize setting count as they were when the Pad was pressed.
#[test]
fn m2_ac_08_changing_quantize_while_a_gate_pad_is_held_does_not_change_its_hit() {
    let mut take = Take::new(vec![gate(2)]);
    take.start(Key::Enter);
    take.play_to(BAR + 6_016);
    take.down(Key::Num2);
    take.play_to(BAR + 6_144);
    take.choose("Quantize", "1/4");
    take.play_to(BAR + 6_016 + 14_976);
    take.up(Key::Num2);
    take.play_to(BAR + 24_064);
    assert_eq!(take.hits(), [(a(2), 240, 480)]);
}

/// 3000 frames, half a Step, before the end of the Count-in is tick −120.
#[test]
fn a_press_in_the_last_half_step_of_the_count_in_sounds_once_then_plays_at_step_0() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Enter);
    take.play_pad(BAR - 3_072, Key::Num1);
    assert_eq!(take.hits(), [], "too early: it only sounds");
    take.play_pad(BAR - 2_816, Key::Num1);
    assert_eq!(take.hits(), [(a(1), 0, 240)], "at once");
    take.play_to(3 * BAR + 1_280);
    assert_eq!(
        take.onsets(),
        [BAR - 3_072, BAR - 2_816, 2 * BAR, 3 * BAR],
        "not at the start of the first pass; the Metronome at −∞ dB is silent"
    );
}

#[test]
fn a_press_in_the_last_half_step_of_a_pass_sounds_once_then_plays_at_step_0() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Space);
    take.play_to(12_800);
    take.tap(Key::Enter);
    // Tick 3722.24.
    let press = BAR - 2_944;
    take.play_pad(press, Key::Num1);
    assert_eq!(take.hits(), [(a(1), 0, 240)], "at once");

    // An edit made after it, and before the next pass, plays in that one (M2-AC-11): a Hit of
    // Pad A1 on beat 3.
    take.click_step(8, 16);
    assert_eq!(take.hits().len(), 2);

    take.play_to(2 * BAR + 1_280);
    assert_eq!(take.onsets(), [press, BAR + 48_000, 2 * BAR]);
}

/// The app may follow the engine late: after the pass the press moves to has started.
#[test]
fn a_press_at_the_end_of_a_pass_that_the_app_hears_of_late_sounds_once() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Space);
    take.tap(Key::Enter);
    let press = BAR - 2_944;
    take.play_to(press);
    take.down(Key::Num1);
    for _ in 0..40 {
        take.buffer();
    }
    take.up(Key::Num1);
    assert_eq!(take.hits(), [(a(1), 0, 240)]);
    take.play_to(2 * BAR + 1_280);
    assert_eq!(take.onsets(), [press, 2 * BAR]);
}

#[test]
fn m2_ac_20_each_recorded_hit_is_one_undoable_edit() {
    let mut take = Take::new(vec![gate(2)]);
    let mut states = vec![take.harness.state().project().clone()];
    take.start(Key::Enter);
    for (frame, key) in [
        (BAR + 6_016, Key::Num1),
        (BAR + 12_032, Key::Num2),
        (BAR + 24_064, Key::Num3),
    ] {
        take.play_pad(frame, key);
        states.push(take.harness.state().project().clone());
    }
    assert_eq!(take.hits().len(), 3);
    for state in states.iter().rev().skip(1) {
        take.undo();
        assert_eq!(take.harness.state().project(), state);
    }
    for state in &states[1..] {
        take.redo();
        assert_eq!(take.harness.state().project(), state);
    }
}

/// As for the Faders in #143: the release must not make an edit that takes the redo away.
#[test]
fn m2_ac_20_undo_while_a_gate_pad_is_held_is_not_overwritten_on_release() {
    let mut take = Take::new(vec![gate(2)]);
    take.start(Key::Enter);
    take.play_pad(BAR + 6_016, Key::Num1);
    let recorded = take.hits();
    take.play_to(BAR + 12_032);
    take.down(Key::Num2);
    take.play_to(BAR + 18_048);
    take.undo();
    assert_eq!(take.hits(), []);
    take.play_to(BAR + 24_064);
    take.up(Key::Num2);
    take.play_to(BAR + 25_600);
    assert_eq!(take.hits(), [], "no Hit of the Pad held during the undo");
    take.redo();
    assert_eq!(take.hits(), recorded, "the redo is still there");
    // Recording goes on.
    take.play_pad(BAR + 36_096, Key::Num2);
    assert_eq!(take.hits().len(), 2);
}

#[test]
fn return_while_playing_records_at_once_and_again_stops_recording_while_playback_goes_on() {
    // A Chop of one second, so its Voices sound when Space is pressed.
    let hit = add_hit(PATTERN, a(1), 1920);
    let mut take = Take::of(project(48_000, vec![hit, silent_metronome()]));
    take.start(Key::Space);
    take.play_pad(6_016, Key::Num3);
    assert_eq!(take.hits().len(), 1, "not recording yet");

    take.tap(Key::Enter);
    assert!(take.plays() && take.overdub_on());
    assert_eq!(take.position(), "1.1.2", "no Count-in");
    take.play_pad(12_032, Key::Num3);
    assert_eq!(take.hits()[0], (a(3), 480, 240));

    take.tap(Key::Enter);
    assert!(take.plays() && !take.overdub_on());
    take.play_pad(18_048, Key::Num3);
    assert_eq!(take.hits().len(), 2, "not recording any more");

    // Space stops everything.
    take.tap(Key::Enter);
    take.play_to(64_000);
    assert_eq!(take.onsets(), [48_000]);
    assert_ne!(take.played[63_999], 0.0);
    take.tap(Key::Space);
    assert!(!take.plays() && !take.overdub_on());
    assert_eq!(take.position(), "1.1.1");
    take.play_pad(64_000 + 1_280, Key::Num3);
    take.play_to(64_000 + BAR);
    // The Hit's Voice had 32 000 of its 48 000 frames left: it was released.
    assert!(take.played[64_000 + 1_280..].iter().all(|&s| s == 0.0));
    assert_eq!(take.hits().len(), 2);

    // Play alone doesn't record.
    take.tap(Key::Space);
    assert!(take.plays() && !take.overdub_on());
}

#[test]
fn space_cancels_the_count_in() {
    let mut take = Take::new(vec![add_hit(PATTERN, a(1), 0)]);
    take.start(Key::Enter);
    take.play_to(48_000);
    take.tap(Key::Space);
    assert!(!take.plays() && !take.overdub_on());
    assert_eq!(take.position(), "1.1.1");
    take.play_to(2 * BAR);
    assert_eq!(take.onsets(), [0_usize; 0], "the Pattern never starts");

    // So does STOP; Overdub also starts with its button.
    take.harness.get_by_label("OVERDUB, Return").click();
    take.frames();
    assert_eq!(take.position(), "COUNT-IN 4");
    take.harness.get_by_label("STOP, Space").click();
    take.frames();
    assert!(!take.plays() && !take.overdub_on());
    take.played.clear();
    take.play_to(2 * BAR);
    assert_eq!(take.onsets(), [0_usize; 0]);
}

#[test]
fn return_during_the_count_in_turns_recording_off_and_the_pattern_still_plays() {
    let mut take = Take::new(vec![add_hit(PATTERN, a(1), 0)]);
    take.start(Key::Enter);
    take.play_to(48_000);
    take.tap(Key::Enter);
    assert!(take.plays() && !take.overdub_on());
    assert_eq!(take.position(), "COUNT-IN 2");
    take.play_pad(BAR + 12_032, Key::Num3);
    assert_eq!(take.hits().len(), 1);
    assert_eq!(take.onsets(), [BAR]);
}

/// Pattern 02, one bar of 3/4 with a Hit on beat 2.
fn other_pattern() -> Vec<Edit> {
    vec![
        Edit::CreatePattern,
        Edit::SetTimeSignature {
            pattern: OTHER,
            time_signature: TimeSignature::ThreeFour,
        },
        add_hit(OTHER, a(1), 960),
        add_hit(PATTERN, a(1), 1920),
    ]
}

#[test]
fn a_pattern_chosen_during_the_count_in_plays_and_records_from_the_first_pass() {
    let mut take = Take::new(other_pattern());
    take.start(Key::Enter);
    take.play_to(24_064);
    take.choose_pattern("Pattern 02");
    take.harness
        .get_by_label("Pattern 02 starts after the Count-in.");
    assert_eq!(take.position(), "COUNT-IN 3", "still the Count-in of 4/4");
    // In the last half Step.
    take.play_pad(BAR - 2_944, Key::Num3);
    take.play_pad(BAR + 12_032, Key::Num4);
    assert_eq!(
        take.hits_of(OTHER),
        [(a(3), 0, 240), (a(4), 480, 240), (a(1), 960, 240)]
    );
    assert_eq!(take.hits(), [(a(1), 1920, 240)]);
    // Its bar lasts 72 000 frames.
    take.play_to(BAR + 72_000 + 25_600 + 64);
    assert_eq!(take.onsets(), [BAR + 24_000, BAR + 72_000 + 24_000]);
}

/// Also while the last pass is still heard, after the engine rendered the first frames of the
/// next one.
#[test]
fn m2_ac_05_a_press_is_recorded_into_the_pattern_whose_pass_it_sounded_in() {
    let mut take = Take::new(vec![Edit::CreatePattern]);
    take.device.set_output_latency(12_800);
    take.start(Key::Space);
    take.tap(Key::Enter);
    take.play_to(12_800);
    take.choose_pattern("Pattern 02");
    take.harness
        .get_by_label("Pattern 02 starts at the end of this pass.");
    // Tick 3604.48 of the first pass, then 240.64 of the second one, not heard yet.
    take.play_pad(90_112, Key::Num3);
    take.play_pad(BAR + 6_016, Key::Num4);
    assert_eq!(take.hits(), [(a(3), 3600, 240)]);
    assert_eq!(take.hits_of(OTHER), [(a(4), 240, 240)]);
}

/// The press is applied in a buffer of no frames at the end of the Count-in or of the first
/// pass, and the app reads it before the engine renders a frame of the next pass (#158).
/// Pattern 02 plays that pass whether it was chosen before the press or after it, before the
/// next buffer.
#[test]
fn m2_ac_05_m2_ac_14_a_press_on_the_first_frame_of_a_pass_goes_to_the_pattern_starting_there() {
    for count_in in [true, false] {
        for chosen_after_the_press in [false, true] {
            let case = format!("Count-in {count_in}, chosen after {chosen_after_the_press}");
            let mut take = Take::new(vec![Edit::CreatePattern]);
            if count_in {
                take.start(Key::Enter);
            } else {
                take.start(Key::Space);
                take.tap(Key::Enter);
            }
            take.play_to(24_064);
            if !chosen_after_the_press {
                take.choose_pattern("Pattern 02");
            }
            take.play_to(BAR);
            take.down(Key::Num3);
            take.device.render_empty_buffer();
            if chosen_after_the_press {
                take.choose_pattern("Pattern 02");
            } else {
                take.frames();
            }
            take.play_to(BAR + BUFFER_FRAMES);
            take.up(Key::Num3);
            take.play_to(BAR + 2 * BUFFER_FRAMES);
            assert_eq!(take.hits_of(OTHER), [(a(3), 0, 240)], "{case}");
            assert_eq!(take.hits(), [], "{case}");
        }
    }
}

/// As above, with nothing queued for the second pass. Pattern 02, chosen once the first frame of
/// that pass has sounded, starts only at its end (M2-AC-14).
#[test]
fn m2_ac_05_m2_ac_14_a_press_on_the_first_frame_of_a_pass_goes_to_the_pattern_playing_on() {
    for chosen in [false, true] {
        let mut take = Take::new(vec![Edit::CreatePattern]);
        take.start(Key::Space);
        take.tap(Key::Enter);
        take.play_to(BAR);
        take.down(Key::Num3);
        take.device.render_empty_buffer();
        take.frames();
        take.buffer();
        if chosen {
            take.choose_pattern("Pattern 02");
            take.harness
                .get_by_label("Pattern 02 starts at the end of this pass.");
        }
        take.play_to(BAR + 2 * BUFFER_FRAMES);
        take.up(Key::Num3);
        take.play_to(BAR + 3 * BUFFER_FRAMES);
        assert_eq!(take.hits(), [(a(3), 0, 240)], "chosen {chosen}");
        assert_eq!(take.hits_of(OTHER), [], "chosen {chosen}");
    }
}

/// The pass that sounds keeps its two bars, 192 000 frames, when the Pattern becomes one bar.
#[test]
fn m2_ac_06_a_press_is_measured_against_the_pass_that_sounds_after_the_pattern_is_shortened() {
    let mut take = Take::new(vec![Edit::SetPatternBars {
        pattern: PATTERN,
        bars: Bars::new(2).expect("in range"),
    }]);
    take.start(Key::Space);
    take.tap(Key::Enter);
    take.play_to(12_800);
    take.choose("Bars", "1");
    // Just before the new end, which the pass goes on past, and past it.
    take.play_pad(BAR - 1_408, Key::Num3);
    take.play_pad(BAR + 24_064, Key::Num3);
    assert_eq!(take.hits(), [], "its Hits past the new end were removed");
    let press = 2 * BAR - 1_536;
    take.play_pad(press, Key::Num1);
    assert_eq!(take.hits(), [(a(1), 0, 240)], "nearest to the pass's end");
    take.play_to(3 * BAR + 1_280);
    assert_eq!(take.onsets(), [press, 3 * BAR]);
}

#[test]
fn a_gate_pad_held_when_recording_or_playback_stops_is_still_recorded() {
    let mut take = Take::new(vec![gate(2)]);
    take.start(Key::Enter);
    take.play_to(BAR + 6_016);
    take.down(Key::Num2);
    take.play_to(BAR + 12_032);
    take.tap(Key::Enter);
    take.play_to(BAR + 6_016 + 14_976);
    take.up(Key::Num2);
    take.play_to(BAR + 24_064);
    assert_eq!(take.hits(), [(a(2), 240, 480)]);

    // Playback stops during the next pass: held from tick 2400.64 to there, 2042.88 ticks,
    // 8.512 Steps.
    take.tap(Key::Enter);
    take.play_to(BAR + 60_032);
    take.down(Key::Num2);
    take.play_to(BAR + 60_032 + 51_072);
    take.tap(Key::Space);
    take.up(Key::Num2);
    assert_eq!(take.hits(), [(a(2), 240, 480), (a(2), 2400, 2160)]);
}

#[test]
fn return_while_the_song_plays_starts_the_count_in_in_its_place() {
    let entry = SongEntry {
        pattern: PATTERN,
        repeats: Repeats::new(4).expect("in range"),
    };
    let mut take = Take::new(vec![
        add_hit(PATTERN, a(1), 1920),
        Edit::AddSongEntry(entry),
    ]);
    take.harness.get_by_label("PLAY SONG").click();
    take.frames();
    take.play_to(12_800);
    take.start(Key::Enter);
    assert_eq!(take.position(), "COUNT-IN 4");
    take.play_pad(BAR + 12_032, Key::Num3);
    assert_eq!(take.hits()[0], (a(3), 480, 240));
    take.play_to(BAR + 51_200);
    assert_eq!(take.onsets(), [BAR + 48_000], "the Song is over");
}

#[test]
fn overdub_goes_on_in_the_chop_view() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Enter);
    show_chop_view(&mut take.harness);
    take.play_pad(BAR + 12_032, Key::Num3);
    assert_eq!(take.hits(), [(a(3), 480, 240)]);
}

/// The engine reports a press only with the next buffer, which here comes after the key that
/// stops what plays or records.
#[test]
fn m2_ac_05_a_press_right_before_space_or_return_is_recorded() {
    for stop in [Key::Space, Key::Enter] {
        let mut take = Take::new(Vec::new());
        take.start(Key::Enter);
        take.play_to(BAR + 12_032); // Tick 481.28.
        take.tap(Key::Num3);
        take.tap(stop);
        take.play_to(BAR + 12_800);
        assert!(!take.overdub_on());
        assert_eq!(take.hits(), [(a(3), 480, 240)], "{stop:?}");
    }
    // Both keys in one frame of the app, key 3 first (#198). Pad A2's Hit at the tick key 3
    // lands on is kept.
    let mut take = Take::new(vec![add_hit(PATTERN, a(2), 480)]);
    take.start(Key::Enter);
    take.play_to(BAR + 12_032);
    // Straight into the input of the next frame: queued, each event would get a frame.
    let pressed = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let events = &mut take.harness.input_mut().events;
    events.extend([pressed(Key::Num3), pressed(Key::Space)]);
    take.harness.step();
    assert!(!take.plays(), "Space stopped playback in that frame");
    assert_eq!(take.hits(), [(a(2), 480, 240), (a(3), 480, 240)]);
}

#[test]
fn a_press_right_before_overdub_is_turned_on_is_not_recorded() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Space);
    take.play_to(12_032);
    take.tap(Key::Num3);
    take.tap(Key::Enter);
    take.play_to(12_800);
    assert!(take.overdub_on());
    assert_eq!(take.hits(), []);
    take.play_pad(24_064, Key::Num4); // Tick 962.56.
    assert_eq!(take.hits(), [(a(4), 960, 240)]);
}

#[test]
fn a_gate_pad_held_when_audio_restarts_with_new_settings_is_recorded() {
    let device = SimulatedDevice::named("Speakers", RATE..=RATE, 64..=512);
    let mut take = Take::on(device, project(50, vec![gate(2), silent_metronome()]));
    take.start(Key::Enter);
    take.play_to(BAR + 6_016); // Tick 240.64.
    take.down(Key::Num2);
    take.play_to(BAR + 6_016 + 14_976); // 599.04 ticks, 2.496 Steps, later.
    take.command(Modifiers::COMMAND, Key::Comma);
    take.harness
        .get_by_role_and_label(Role::RadioButton, "256")
        .click();
    take.frames();
    assert_eq!(take.device.streams_built(), 2, "audio restarted");
    assert_eq!(take.hits(), [(a(2), 240, 480)]);
    take.up(Key::Num2);
    assert_eq!(take.hits().len(), 1);
}

#[test]
fn m2_ac_11_a_hit_drawn_where_an_early_one_was_undone_plays_in_the_next_pass() {
    let mut take = Take::new(Vec::new());
    take.start(Key::Space);
    take.tap(Key::Enter);
    let press = BAR - 2_944;
    take.play_pad(press, Key::Num1);
    assert_eq!(take.hits(), [(a(1), 0, 240)]);
    take.undo();
    assert_eq!(take.hits(), []);
    take.click_step(0, 16);
    assert_eq!(take.hits().len(), 1);
    take.play_to(BAR + 1_280);
    assert_eq!(take.onsets(), [press, BAR]);
}

/// A new Pattern can get the id of the one deleted.
#[test]
fn a_gate_pad_held_while_its_pattern_is_deleted_is_not_recorded_into_a_new_one() {
    let mut take = Take::new(vec![gate(2), Edit::CreatePattern]);
    take.choose_pattern("Pattern 02");
    take.start(Key::Space);
    take.tap(Key::Enter);
    take.play_to(48_000);
    take.down(Key::Num2);
    take.play_to(51_200);
    for button in ["DELETE", "NEW"] {
        take.harness.get_by_label(button).click();
        take.frames();
    }
    assert_eq!(take.hits_of(OTHER), [], "the id is taken again");
    take.play_to(BAR + 12_800);
    take.up(Key::Num2);
    take.play_to(BAR + 14_080);
    assert_eq!(take.hits_of(OTHER), []);
    assert_eq!(take.hits(), []);
}

/// Held for the rest of a pass of one bar, 3584 ticks, and one of two bars, 7680 more: longer
/// than the Pattern, so the Hit lasts all of it.
#[test]
fn m2_ac_08_a_gate_pad_held_while_its_pattern_is_made_longer_counts_the_passes_as_they_were() {
    let mut take = Take::new(vec![gate(2)]);
    take.start(Key::Space);
    take.tap(Key::Enter);
    take.play_to(6_400); // Tick 256.
    take.down(Key::Num2);
    take.play_to(12_800);
    take.choose("Bars", "2");
    take.play_to(3 * BAR + 1_280);
    // The engine times a release itself; when playback stops, the app does.
    take.tap(Key::Space);
    assert_eq!(take.hits(), [(a(2), 240, 7_680)]);
}

/// The Play View rendered, with the Pattern of `m2_transport_bar_playing`.
fn rendered(device: &SimulatedDevice) -> Harness<'static, App> {
    let poly = Edit::SetPadSettings {
        pad: a(1),
        settings: PadSettings {
            voice_mode: VoiceMode::Poly,
            ..PadSettings::default()
        },
    };
    let (project, sources) = project(24_000, vec![poly, add_hit(PATTERN, a(1), 0)]);
    let mut harness = start_app_with_project_rendered(device, project, sources);
    harness.key_press(Key::Enter);
    harness.run();
    harness
}

fn render(harness: &mut Harness<'static, App>, device: &SimulatedDevice, buffers: usize) {
    for _ in 0..buffers {
        device.render_buffer();
        harness.step();
    }
}

/// The second beat of the Count-in, as in `design/screens/m2/sequencer-states.png`.
#[test]
fn m2_transport_bar_count_in_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let mut harness = rendered(&device);
    render(&mut harness, &device, 200);
    harness.snapshot("m2_transport_bar_count_in");
}

/// While recording, after a press of Pad A2 that shows in the Grid.
#[test]
fn m2_transport_bar_recording_matches_the_approved_snapshot() {
    let device = SimulatedDevice::new();
    let mut harness = rendered(&device);
    render(&mut harness, &device, 750 + 47);
    harness.key_press(Key::Num2);
    render(&mut harness, &device, 50);
    harness.snapshot("m2_transport_bar_recording");
}
