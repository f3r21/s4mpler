//! Seam 4 of ADR-0010: the composite M2 scenarios of the verification ticket (#137), written
//! from the M2 spec (#78), its notes and #150 alone. The first is the spec's own example: a
//! 6/8 Pattern at 93.7 BPM with Swing 62 % at 1/16 is overdubbed for two passes with a Gate
//! Pad held across the loop point, chained with a 4/4 Pattern in a Song, saved, reopened in a
//! fresh app and played. The second changes a Song while it plays.
//!
//! What the device plays is compared frame by frame with Voices placed by the spec's formula
//! in whole numbers.

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Event, Key, Modifiers, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, ProjectDialogs, SourceAudio};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, PadSettings, PatternId, Project,
    Source, SourceFrames, SourceId, TriggerMode,
};
use support::{
    BUFFER_FRAMES, PLAYED_GAIN, SimulatedDevice, show_play_view, start_app_with_dialogs,
    start_app_with_project,
};

/// The ticks of a bar, from the spec: numerator × 3840 / denominator.
const SIX_EIGHT: u64 = 2_880;
const FOUR_FOUR: u64 = 3_840;
/// The frames of the Chops of the One-shot Pads, A1 and A3.
const SHORT: usize = 50;
/// The frames of the Chop of the Gate Pad, A2: longer than it is ever held.
const LONG: usize = 100_000;
/// The level of the Chop of each of Pads A1 to A3, so that a sum tells which of them sound.
const LEVELS: [f32; 3] = [0.5, 0.25, 0.125];

const FIRST: PatternId = PatternId(0);
const SECOND: PatternId = PatternId(1);

fn a(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("test Pads are 1 to 16")
}

/// The one Source of the tests: the Chops of Pads A1 to A3 back to back.
fn source_frames() -> Vec<[f32; 2]> {
    [SHORT, LONG, SHORT]
        .iter()
        .zip(LEVELS)
        .flat_map(|(&frames, level)| std::iter::repeat_n([level; 2], frames))
        .collect()
}

/// A new Project with the Source at `rate` and its Chops on Pads A1 to A3, A2 in Gate mode.
fn project_with_chops(rate: u32, file_name: &str, content_hash: String) -> OpenProject {
    let id = SourceId(0);
    let mut project = OpenProject::new(Project::new());
    let mut edits = vec![Edit::AddSource(Source {
        id,
        file_name: file_name.to_owned(),
        content_hash: ContentHash(content_hash),
        sample_rate: rate,
        channels: Channels::Stereo,
        length: SourceFrames(source_frames().len() as u64),
    })];
    let mut start = 0;
    for (number, frames) in (1..).zip([SHORT, LONG, SHORT]) {
        let end = start + frames as u64;
        edits.push(Edit::CreateChop {
            chop: Chop {
                source: id,
                start: SourceFrames(start),
                end: SourceFrames(end),
            },
            selected: a(number),
            bank: Bank::A,
        });
        start = end;
    }
    edits.push(Edit::SetPadSettings {
        pad: a(2),
        settings: PadSettings {
            trigger_mode: TriggerMode::Gate,
            ..PadSettings::default()
        },
    });
    for edit in edits {
        project.apply(edit).expect("the edit fits the new Project");
    }
    project
}

/// Saves [`project_with_chops`] at 48 kHz into `folder`, with its Source.
fn write_project(folder: &Path) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let sources = folder.join("sources");
    std::fs::create_dir_all(&sources).expect("the sources folder is created");
    let path = sources.join("levels.wav");
    let mut writer = hound::WavWriter::create(&path, spec).expect("the test WAV is written");
    for sample in source_frames().into_iter().flatten() {
        writer
            .write_sample(sample)
            .expect("the test WAV is written");
    }
    writer.finalize().expect("the test WAV is written");
    let bytes = std::fs::read(&path).expect("the test WAV is there");
    project_with_chops(48_000, "levels.wav", s4mpler_media::content_hash(&bytes))
        .save(folder)
        .expect("the Project is saved");
}

/// The frame of a position in tenths of a tick, where Swing can put a Hit, at 93.7 BPM:
/// round(t / 960 × 60 / T × `rate`).
fn frame(tenth_ticks: u64, rate: u32) -> usize {
    let exact = u128::from(tenth_ticks) * 60 * u128::from(rate);
    let one_frame = 960 * 937;
    let (whole, rest) = (exact / one_frame, exact % one_frame);
    let rounded = if rest >= one_frame - rest {
        whole + 1
    } else {
        whole
    };
    usize::try_from(rounded).expect("it is a frame")
}

/// The start of the buffer that plays `tick` at 48 kHz, at most four ticks before it: where a
/// key pressed then is heard.
fn buffer_at(tick: u64) -> usize {
    frame(10 * tick, 48_000) / BUFFER_FRAMES * BUFFER_FRAMES
}

/// One Voice: its Pad in Bank A, and the frames it sounds in, from the first to the one after
/// the last.
type Voice = (u8, usize, usize);

/// A Voice of One-shot Pad `number` from `start`.
fn short(number: u8, start: usize) -> Voice {
    (number, start, start + SHORT)
}

/// Fails unless `played` is `voices`, each at velocity 100, from frame `from` on.
#[track_caller]
fn assert_sounds_as(played: &[f32], voices: &[Voice], from: usize) {
    let mut expected = vec![0.0; played.len()];
    for &(number, start, end) in voices {
        let level = LEVELS[usize::from(number) - 1] * PLAYED_GAIN;
        for sample in &mut expected[start..end.min(played.len())] {
            *sample += level;
        }
    }
    for (frame, (played, expected)) in played.iter().zip(&expected).enumerate().skip(from) {
        assert!(
            (played - expected).abs() <= 1e-5,
            "frame {frame}: {played}, expected {expected}"
        );
    }
}

/// The app being played, with the left channel of what its device played since the last
/// [`Take::begin`].
struct Take {
    harness: Harness<'static, App>,
    device: SimulatedDevice,
    played: Vec<f32>,
}

impl Take {
    /// A fresh app that opened the Project in `folder` with ⌘O, in the Play View.
    fn open(folder: &Path, untitled: PathBuf) -> Self {
        let device = SimulatedDevice::new();
        let picked = folder.to_owned();
        let asked = Rc::new(RefCell::new(0));
        let asks = Rc::clone(&asked);
        let dialogs = ProjectDialogs {
            pick_project: Box::new(move || {
                *asks.borrow_mut() += 1;
                Some(picked.clone())
            }),
            pick_save_location: Box::new(|| unreachable!("the Project has a folder")),
            offer_restore: Box::new(|_| false),
            ..ProjectDialogs::default()
        };
        let mut harness = start_app_with_dialogs(
            &device,
            &untitled,
            Vec::new(),
            |_| dialogs,
            Box::new(|_| unreachable!("no untitled Project is damaged")),
        );
        harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
        harness.step();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !(harness.state().is_playable(SourceId(0)) && harness.state().waveforms_ready()) {
            assert!(Instant::now() < deadline, "the Source loads within 30 s");
            std::thread::sleep(Duration::from_millis(5));
            harness.step();
        }
        harness.run();
        assert_eq!(*asked.borrow(), 1, "⌘O asks once");
        show_play_view(&mut harness);
        Self::of(harness, device)
    }

    fn of(harness: Harness<'static, App>, device: SimulatedDevice) -> Self {
        Self {
            harness,
            device,
            played: Vec::new(),
        }
    }

    /// A few frames of the app: playback keeps `Harness::run` from ending.
    fn frames(&mut self) {
        for _ in 0..4 {
            self.harness.step();
        }
    }

    /// What the device plays counts from here.
    fn begin(&mut self) {
        self.played.clear();
    }

    fn tap(&mut self, key: Key) {
        self.harness.key_press(key);
        self.frames();
    }

    fn command(&mut self, modifiers: Modifiers, key: Key) {
        self.harness.key_press_modifiers(modifiers, key);
        self.frames();
    }

    fn click(&mut self, button: &str) {
        self.harness
            .get_by_role_and_label(Role::Button, button)
            .click();
        self.frames();
    }

    fn type_value(&mut self, readout: &str, text: &str) {
        self.harness
            .get_by_role_and_label(Role::TextInput, readout)
            .set_text_value_accesskit(text);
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

    /// Clicks the Pattern of the list whose name starts with `number`, such as "Pattern 01".
    fn choose_pattern(&mut self, number: &str) {
        self.harness
            .get_by(|node| {
                node.role() == Role::ListItem
                    && node.label().is_some_and(|label| label.starts_with(number))
            })
            .click();
        self.frames();
    }

    /// Clicks Step `step`, from 0, of the row of Pad `number` in the Grid, where the Pattern
    /// has `steps` Steps.
    fn click_step(&mut self, number: u8, step: usize, steps: usize) {
        let grid = self.harness.get_by_label("Grid").rect();
        let row = self.harness.get_by_label(&format!("Row A{number}")).rect();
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

    /// Plays to the start of the buffer that holds frame `frame`, the app following each
    /// buffer.
    fn play_to(&mut self, frame: usize) {
        assert!(self.played.len() <= frame, "already past {frame}");
        while self.played.len() + BUFFER_FRAMES <= frame {
            let buffer = self.device.render_buffer();
            assert!(buffer.iter().all(|[left, right]| left == right), "centred");
            self.played.extend(buffer.iter().map(|[left, _]| *left));
            self.harness.step();
        }
        self.harness.step();
    }

    /// Holds Pad key `key` between two frames.
    fn hold(&mut self, key: Key, [from, to]: [usize; 2]) {
        self.play_to(from);
        self.harness.key_down(key);
        self.frames();
        self.play_to(to);
        self.harness.key_up(key);
        self.frames();
    }

    /// Plays Pad key `key` at `frame`, for a buffer.
    fn play_pad(&mut self, key: Key, frame: usize) {
        self.hold(key, [frame, frame + BUFFER_FRAMES]);
    }

    fn project(&self) -> &Project {
        self.harness.state().project()
    }

    /// The Hits of `pattern` as Pad number, tick, velocity and length.
    fn hits(&self, pattern: PatternId) -> Vec<(u8, u32, u8, u32)> {
        let pattern = self.project().pattern(pattern).expect("the Pattern exists");
        let hits = pattern.hits.iter();
        hits.map(|hit| {
            let number = (1..=16).find(|&number| a(number) == hit.pad);
            let number = number.expect("the tests play Bank A");
            (number, hit.tick.0, hit.velocity.get(), hit.length.0)
        })
        .collect()
    }

    fn plays(&self) -> bool {
        self.harness.query_by_label("STOP, Space").is_some()
    }

    /// The numbers of the Patterns whose LED is lit in the Pattern list.
    fn lit(&self) -> Vec<String> {
        self.harness
            .query_all_by_role(Role::ListItem)
            .filter_map(|node| {
                let label = node.accesskit_node().label()?;
                let label = label.strip_suffix(", playing")?;
                Some(label.split(", ").next()?.to_owned())
            })
            .collect()
    }

    fn has_playhead(&self) -> bool {
        self.harness.query_by_label("Grid playhead").is_some()
    }
}

/// The Voices of one pass of a Pattern that starts at `start`, in ticks, at `rate`, of Hits
/// given as Pad number, where each plays in tenths of a tick, and how long it lasts.
fn pass(start: u64, hits: &[(u8, u64, u64)], rate: u32) -> Vec<Voice> {
    let at = |tenth_ticks| frame(10 * start + tenth_ticks, rate);
    let voice = |&(number, plays, length): &(u8, u64, u64)| match number {
        2 => (number, at(plays), at(plays + length)),
        _ => short(number, at(plays)),
    };
    hits.iter().map(voice).collect()
}

/// The spec's own example, end to end. Checks, in order: M2-AC-04 (Count-in), M2-AC-05 and
/// M2-AC-06 (recorded and quantized Hits), M2-AC-08 (a Gate Pad held across the loop point),
/// M2-AC-02, M2-AC-03, M2-AC-09 and M2-AC-11 (what the next passes play), M2-AC-24 (stop),
/// M2-AC-20 (undo and redo), M2-AC-13 (Hits drawn in the Grid), M2-AC-21 (saved and loaded
/// equal) and M2-AC-17 (the Song).
#[test]
fn m2_verification_m2_ac_21_a_beat_overdubbed_chained_saved_and_reopened_plays_as_the_spec_says() {
    const RATE: u32 = 48_000;
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    write_project(&folder);
    let mut take = Take::open(&folder, temp.path().join("Untitled"));

    take.type_value("Tempo", "93.7");
    take.choose("Time Signature", "6/8");
    take.type_value("Swing", "62");
    let empty = take.project().clone();
    assert_eq!(empty.tempo().tenths(), 937);

    // Ticks from Return on: the Count-in, then the passes.
    let [first, second, third] = [1, 2, 3].map(|bar| bar * SIX_EIGHT);
    take.tap(Key::Enter);
    take.begin();
    // In the last half Step of the Count-in: Step 0.
    let early = buffer_at(first - 90);
    take.play_pad(Key::Num1, early);
    // Late for Step 1, for Step 4 and for Step 6, by less than half a Step.
    let hats = [first + 250, first + 1_000].map(buffer_at);
    for hat in hats {
        take.play_pad(Key::Num3, hat);
    }
    let kick = buffer_at(first + 1_540);
    take.play_pad(Key::Num1, kick);
    // From just after Step 11 to the next pass, for 624 ticks: 2.6 Steps.
    let held = [first + 2_650, second + 394].map(buffer_at);
    take.hold(Key::Num2, held);
    // Late for Step 7.
    let last_hat = buffer_at(second + 1_700);
    take.play_pad(Key::Num3, last_hat);
    let recorded = [
        (1, 0, 100, 240),
        (3, 240, 100, 240),
        (3, 960, 100, 240),
        (1, 1_440, 100, 240),
        (3, 1_680, 100, 240),
        (2, 2_640, 100, 720),
    ];
    take.play_to(buffer_at(second + 2_100));
    assert_eq!(take.hits(FIRST), recorded);
    // Return stops recording, not playback. Space stops that while the Gate Pad's Hit sounds.
    take.tap(Key::Enter);
    let not_recorded = buffer_at(second + 2_300);
    take.play_pad(Key::Num3, not_recorded);
    let stop = buffer_at(third + 2_800);
    take.play_to(stop);
    assert!(take.plays());
    take.tap(Key::Space);
    assert!(!take.plays());
    take.play_to(stop + 10 * BUFFER_FRAMES);
    assert_eq!(take.hits(FIRST), recorded, "nothing after Return");

    // The Metronome, off, clicks on the six beats of the Count-in only. A click starts after
    // at least 10 ms of silence.
    let count_in = &take.played[..early];
    let starts = |&frame: &usize| {
        let before = &count_in[frame.saturating_sub(480)..frame];
        count_in[frame] != 0.0 && before.iter().all(|&sample| sample == 0.0)
    };
    let clicks: Vec<usize> = (0..early).filter(starts).collect();
    // Worked out by hand: a tick is 32.017 075 8 frames and a beat 480 ticks, 15 368.196.
    assert_eq!(clicks, [0, 15_368, 30_736, 46_105, 61_473, 76_841]);
    let peak = |beat: usize| {
        let click = &count_in[beat..beat + 1_000];
        click.iter().fold(0.0_f32, |peak, &s| peak.max(s.abs()))
    };
    for &beat in &clicks[1..] {
        assert!(peak(beat) < peak(0), "beat 1 is louder");
    }

    // An odd Step of 1/16 plays (2 × 0.62 − 1) × 240 = 57.6 ticks late. What was recorded in
    // one pass plays from the next one on.
    let swung = [
        (1, 0, 0),
        (3, 2_976, 0),
        (3, 9_600, 0),
        (1, 14_400, 0),
        (3, 17_376, 0),
        (2, 26_976, 7_200),
    ];
    let mut voices = vec![
        short(1, early),
        short(3, hats[0]),
        short(3, hats[1]),
        short(1, kick),
        (2, held[0], held[1]),
        short(3, last_hat),
        short(3, not_recorded),
    ];
    voices.extend(pass(second, &swung[..4], RATE));
    voices.extend(pass(third, &swung, RATE));
    let gate = voices.last_mut().expect("the Gate Pad's Hit is the last");
    assert!(gate.1 < stop && stop < gate.2, "stopped while it sounds");
    gate.2 = stop;
    // The last click of the Count-in is over by then.
    assert_sounds_as(&take.played, &voices, frame(10 * (first - 200), RATE));

    // Each recorded Hit is one edit.
    let overdubbed = take.project().clone();
    for _ in recorded {
        take.command(Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(take.project(), &empty);
    for _ in recorded {
        take.command(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    }
    assert_eq!(take.project(), &overdubbed);

    // A bar of 4/4 without Swing, drawn in the Grid.
    take.click("NEW");
    for (number, step) in [(1, 0), (3, 1), (1, 8), (2, 15)] {
        take.click_step(number, step, 16);
    }
    assert_eq!(
        take.hits(SECOND),
        [
            (1, 0, 100, 240),
            (3, 240, 100, 240),
            (1, 1_920, 100, 240),
            (2, 3_600, 100, 240)
        ]
    );
    let straight = [(1, 0, 0), (3, 2_400, 0), (1, 19_200, 0), (2, 36_000, 2_400)];

    // The 6/8 Pattern twice, the 4/4 one, and the 6/8 one again.
    take.choose_pattern("Pattern 01");
    take.click("ADD P01");
    take.click("More repeats");
    take.choose_pattern("Pattern 02");
    take.click("ADD P02");
    take.choose_pattern("Pattern 01");
    take.click("ADD P01");
    let song = take.project().song().iter();
    let song: Vec<_> = song
        .map(|entry| (entry.pattern, entry.repeats.get()))
        .collect();
    assert_eq!(song, [(FIRST, 2), (SECOND, 1), (FIRST, 1)]);

    take.command(Modifiers::COMMAND, Key::S);
    let saved = take.project().clone();
    drop(take);
    let mut take = Take::open(&folder, temp.path().join("Other"));
    assert_eq!(take.project(), &saved, "M2-AC-21");

    take.click("PLAY SONG");
    take.begin();
    let four_four = 2 * SIX_EIGHT;
    let last = four_four + FOUR_FOUR;
    let end = frame(10 * (last + SIX_EIGHT), RATE);
    take.play_to(end - 1_000);
    assert!(take.plays());
    take.play_to(end + 10_000);
    assert!(!take.plays(), "the Song stops by itself");

    let mut voices = Vec::new();
    for (start, hits) in [
        (0, &swung[..]),
        (SIX_EIGHT, &swung),
        (four_four, &straight),
        (last, &swung),
    ] {
        voices.extend(pass(start, hits, RATE));
    }
    // The Gate Pad's Hit lasts past the end of its pass and of its entry, but the end of the
    // Song releases it.
    let gate = voices.last_mut().expect("the Gate Pad's Hit is the last");
    assert!(gate.2 > end);
    gate.2 = end;
    assert_sounds_as(&take.played, &voices, 0);
}

/// The notes on changes to the Song while it plays, and #150, together, at 44.1 kHz: choosing
/// another Pattern leaves the Song alone, edited Patterns play from their next pass, a removed
/// entry still plays until the Song starts again, and the LED and the playhead follow what
/// sounds.
#[test]
fn m2_verification_m2_ac_11_m2_ac_17_a_song_edited_while_it_plays_changes_as_the_spec_says() {
    const RATE: u32 = 44_100;
    let device = SimulatedDevice::offering(RATE, 128..=128);
    let project = project_with_chops(RATE, "levels.wav", "levels".to_owned());
    let audio = StereoBuffer::new(SampleRate::from_hz(RATE), source_frames());
    let harness = start_app_with_project(
        &device,
        project.project().clone(),
        SourceAudio::from([(SourceId(0), audio)]),
    );
    let mut take = Take::of(harness, device);

    // P01: 6/8 with Swing, P02: 4/4. The Song: P01 ×2, P02, P01.
    take.type_value("Tempo", "93.7");
    take.choose("Time Signature", "6/8");
    take.type_value("Swing", "62");
    take.click_step(1, 0, 12);
    take.click_step(3, 1, 12);
    take.click("ADD P01");
    take.click("More repeats");
    take.click("NEW");
    take.click_step(1, 4, 16);
    take.click("ADD P02");
    take.choose_pattern("Pattern 01");
    take.click("ADD P01");

    let at = |tick: u64| frame(10 * tick, RATE);
    let (four_four, last) = (2 * SIX_EIGHT, 2 * SIX_EIGHT + FOUR_FOUR);
    take.click("PLAY SONG");
    take.begin();
    take.play_to(at(500));
    assert_eq!(take.lit(), ["Pattern 01"]);
    assert!(take.has_playhead());

    // The last entry, selected since it was added, goes: it still plays this time.
    take.click("REMOVE");
    assert_eq!(take.project().song().len(), 2);
    // A Hit on Step 7 of P01, in its first pass: it plays from the second one on.
    take.click_step(3, 7, 12);
    // Another Pattern is chosen and edited before it plays. None is due next.
    take.choose_pattern("Pattern 02");
    assert_eq!(take.lit(), ["Pattern 01"]);
    assert!(!take.has_playhead(), "the Grid shows another Pattern");
    assert!(take.harness.query_by_label_contains(", next").is_none());
    take.click_step(3, 8, 16);

    take.play_to(at(four_four + 500));
    assert_eq!(take.lit(), ["Pattern 02"]);
    assert!(take.has_playhead());
    take.play_to(at(last + 500));
    assert_eq!(take.lit(), ["Pattern 01"], "the removed entry");
    assert!(!take.has_playhead());
    take.play_to(at(last + SIX_EIGHT) + 10_000);
    assert!(!take.plays());
    assert_eq!(take.lit(), [""; 0]);

    // An odd Step of 1/16 plays 57.6 ticks late in P01, and on time in P02.
    let before = [(1, 0, 0), (3, 2_976, 0)];
    let edited = [(1, 0, 0), (3, 2_976, 0), (3, 17_376, 0)];
    let straight = [(1, 9_600, 0), (3, 19_200, 0)];
    let mut voices = pass(0, &before, RATE);
    voices.extend(pass(SIX_EIGHT, &edited, RATE));
    voices.extend(pass(four_four, &straight, RATE));
    voices.extend(pass(last, &edited, RATE));
    assert_sounds_as(&take.played, &voices, 0);

    // Started again, the Song has the entries of the strip.
    take.click("PLAY SONG");
    take.begin();
    take.play_to(at(last) + 10_000);
    assert!(!take.plays());
    let mut voices = pass(0, &edited, RATE);
    voices.extend(pass(SIX_EIGHT, &edited, RATE));
    voices.extend(pass(four_four, &straight, RATE));
    assert_sounds_as(&take.played, &voices, 0);
}
