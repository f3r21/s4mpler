//! Seam 4 of ADR-0010: the composite M1 scenario of the verification ticket (#42),
//! written from the M1 spec (#22) alone. Two generated Sources are imported, one is
//! tap-chopped into five Chops and a range of the other is made into a Chop; two Pads
//! share a Choke Group and one is set to Gate, loop and reverse; the Project is saved,
//! reopened in a fresh app, and a key sequence is played into a simulated device.
//!
//! Expected audio comes from the generated files and the spec's rules, not from the
//! app: the first Source is positive "noise" in which every frame's value names the
//! frame, so any frame the app plays tells where in the Source it came from.

mod support;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{Key, Modifiers, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, ProjectDialogs};
use s4mpler_project::{
    Bank, ChokeGroup, Chop, PadId, Project, Release, SourceFrames, SourceId, TriggerMode,
};
use support::{BUFFER_FRAMES, SimulatedDevice, at_full_velocity, start_app_with_dialogs};

const RATE: u32 = 48_000;
/// Both Sources last 1 s.
const SOURCE_FRAMES: u64 = RATE as u64;
/// Multiplier that scatters frame numbers over the drums' levels; coprime to 48 000,
/// so no two frames share a level.
const SCATTER: u64 = 7_919;
/// The bass is a 100 Hz sine: it crosses zero every 240 frames.
const CROSSING_FRAMES: u64 = 240;
/// 10 ms at 48 kHz: the loop crossfade and the release set on A3.
const TEN_MS: usize = 480;
/// 2 ms at 48 kHz: the longest a choke, a Mono restart or a stop may take to fade out.
const FADE_FRAMES: usize = 96;

/// Left channel of frame `frame` of `drums.wav`: between 0.05 and 0.25, never zero, so
/// the Source has no zero crossing and taps stay where they fall.
fn drums(frame: u64) -> f32 {
    0.05 + 0.2 * ((frame * SCATTER) % SOURCE_FRAMES) as f32 / SOURCE_FRAMES as f32
}

/// Frame `frame` of `drums.wav`: the right channel is half the left.
fn drums_frame(frame: u64) -> [f32; 2] {
    let left = drums(frame);
    [left, 0.5 * left]
}

/// The drums frame whose left channel is `level`, if `level` is one of them within
/// 1e-6.
fn drums_frame_of(level: f32, frames_of_scatter: &[u64]) -> Option<u64> {
    let scattered = ((level - 0.05) / 0.2 * SOURCE_FRAMES as f32).round();
    if !(0.0..SOURCE_FRAMES as f32).contains(&scattered) {
        return None;
    }
    let frame = frames_of_scatter[scattered as usize];
    ((drums(frame) - level).abs() <= 1e-6).then_some(frame)
}

/// Frame `frame` of the mono `bass.wav`: a 100 Hz sine half a frame out of phase, so
/// its sign changes between frames 240k − 1 and 240k.
fn bass(frame: u64) -> f32 {
    let phase = std::f64::consts::TAU * 100.0 * (frame as f64 + 0.5) / f64::from(RATE);
    (0.2 * phase.sin()) as f32
}

fn write_wav(path: &Path, channels: u16, frame: impl Fn(u64) -> Vec<f32>) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).expect("the test WAV is written");
    for n in 0..SOURCE_FRAMES {
        for sample in frame(n) {
            writer
                .write_sample(sample)
                .expect("the test WAV is written");
        }
    }
    writer.finalize().expect("the test WAV is written");
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pads are 1 to 16")
}

/// Dialogs that open `open` and save to `save`, each once.
fn dialogs(open: Option<PathBuf>, save: Option<PathBuf>) -> ProjectDialogs {
    let open = Rc::new(RefCell::new(VecDeque::from_iter(open)));
    let save = Rc::new(RefCell::new(VecDeque::from_iter(save)));
    ProjectDialogs {
        pick_project: Box::new(move || {
            let answer = open.borrow_mut().pop_front();
            Some(answer.expect("the test prepares every answer of the Open dialog"))
        }),
        pick_save_location: Box::new(move || {
            let answer = save.borrow_mut().pop_front();
            Some(answer.expect("the test prepares every answer of the Save As dialog"))
        }),
        offer_restore: Box::new(|_| false),
        ..ProjectDialogs::default()
    }
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn press_with(harness: &mut Harness<'static, App>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

/// Steps the app until every Source is playable and its peaks are built.
fn wait_until_loaded(harness: &mut Harness<'static, App>) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let app = harness.state();
        let ids: Vec<SourceId> = app.project().sources().iter().map(|s| s.id).collect();
        if ids.len() == 2 && ids.iter().all(|&id| app.is_playable(id)) && app.waveforms_ready() {
            break;
        }
        assert!(Instant::now() < deadline, "both Sources load within 30 s");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run();
}

fn shows_view(harness: &Harness<'static, App>, view: &str) -> bool {
    harness
        .get_by_role_and_label(Role::RadioButton, view)
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

/// Switches to `view` (`CHOP` or `PLAY`) with ⌘1 or ⌘2 unless it is already shown.
fn show_view(harness: &mut Harness<'static, App>, view: &str) {
    if !shows_view(harness, view) {
        match view {
            "CHOP" => support::show_chop_view(harness),
            _ => support::show_play_view(harness),
        }
    }
    assert!(shows_view(harness, view), "the {view} view is shown");
}

fn render(device: &SimulatedDevice, buffers: usize) {
    for _ in 0..buffers {
        device.render_buffer();
    }
}

/// Drags the pointer from `from` to `to` with the primary button held, one move per
/// frame, as a hand does.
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

/// Clicks Pad `label` (a prefix of its label, e.g. `Pad A3, key 3,`) to select it, then
/// stops the Voice the click started and lets it fade.
fn select_pad(
    harness: &mut Harness<'static, App>,
    device: &SimulatedDevice,
    label: &str,
    key: Key,
) {
    harness.get_by_label_contains(label).click();
    harness.run();
    press_with(harness, Modifiers::SHIFT, key);
    render(device, 3);
}

fn click(harness: &mut Harness<'static, App>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).click();
    harness.run();
}

fn chop_on(project: &Project, pad: PadId) -> Option<Chop> {
    project.pad(pad).chop
}

fn drums_chop(start: u64, end: u64) -> Chop {
    Chop {
        source: SourceId(0),
        start: SourceFrames(start),
        end: SourceFrames(end),
    }
}

/// Builds the Project of the scenario in a fresh app and saves it to `saved`. Returns
/// the Project as saved.
fn build_and_save(files: &Path, untitled: &Path, saved: &Path) -> Project {
    let drums_path = files.join("drums.wav");
    let bass_path = files.join("bass.wav");
    write_wav(&drums_path, 2, |n| drums_frame(n).to_vec());
    write_wav(&bass_path, 1, |n| vec![bass(n)]);
    let device = SimulatedDevice::new();
    let dialogs = dialogs(None, Some(saved.to_owned()));
    let mut harness = start_app_with_dialogs(
        &device,
        untitled,
        vec![drums_path.clone(), bass_path.clone()],
        |_| dialogs,
        Box::new(|_| unreachable!("no untitled Project is damaged")),
    );

    // Import both Sources with ⌘I.
    press_with(&mut harness, Modifiers::COMMAND, Key::I);
    wait_until_loaded(&mut harness);
    let names: Vec<String> = harness
        .state()
        .project()
        .sources()
        .iter()
        .map(|source| source.file_name.clone())
        .collect();
    assert_eq!(
        names,
        ["drums.wav", "bass.wav"],
        "M1-AC-01: both are Sources"
    );
    assert_eq!(
        harness.state().project().sources()[0].id,
        SourceId(0),
        "the drums are the first Source"
    );

    // Tap-chop the drums: Space, then T after 40, 80, 120, 160 and 200 buffers, and
    // Space again after 240. The drums never cross zero, so nothing snaps.
    show_view(&mut harness, "CHOP");
    harness.get_by_label_contains("drums.wav, ").click();
    harness.run();
    press(&mut harness, Key::Space);
    for _ in 0..5 {
        render(&device, 40);
        press(&mut harness, Key::T);
    }
    render(&device, 40);
    press(&mut harness, Key::Space);
    render(&device, 1);
    harness.run();
    let project = harness.state().project().clone();
    let tap = |n: u64| n * 40 * BUFFER_FRAMES as u64;
    for number in 1..=5_u8 {
        let n = u64::from(number);
        assert_eq!(
            chop_on(&project, pad(Bank::A, number)),
            Some(drums_chop(tap(n), tap(n + 1))),
            "M1-AC-09: tap Chop {number} on A{number}"
        );
    }

    // Select 0.25–0.5 s of the bass in the Overview and make it a Chop with Return.
    harness.get_by_label_contains("bass.wav, ").click();
    harness.run();
    let inner = harness
        .get_by_label("Overview")
        .rect()
        .shrink(s4mpler_ui::tokens().space.s1);
    let x = |seconds: f32| inner.left() + inner.width() * seconds;
    let y = inner.center().y;
    drag(&mut harness, Pos2::new(x(0.25), y), Pos2::new(x(0.5), y));
    press(&mut harness, Key::Enter);
    let bass_chop =
        chop_on(harness.state().project(), pad(Bank::A, 6)).expect("M1-AC-07: A6 holds the bass");
    assert_eq!(bass_chop.source, SourceId(1));
    let point = SOURCE_FRAMES as f32 / inner.width();
    for (boundary, dragged) in [(bass_chop.start.0, 12_000), (bass_chop.end.0, 24_000)] {
        assert!(
            (boundary as f32 - dragged as f32).abs() <= CROSSING_FRAMES as f32 + 2.0 * point,
            "M1-AC-08: {boundary} lies within 5 ms of the dragged {dragged}"
        );
        let to_crossing = (boundary + 1) % CROSSING_FRAMES;
        assert!(
            to_crossing <= 1,
            "M1-AC-08: {boundary} sits on a zero crossing of the bass"
        );
    }

    // In the Play View: A1 and A2 into Choke Group 1; A3 to Gate, loop, reverse and a
    // 10 ms release.
    show_view(&mut harness, "PLAY");
    support::show_pad_settings(&mut harness);
    for (label, key) in [("Pad A1, key 1,", Key::Num1), ("Pad A2, key 2,", Key::Num2)] {
        select_pad(&mut harness, &device, label, key);
        click(&mut harness, Role::RadioButton, "1");
    }
    select_pad(&mut harness, &device, "Pad A3, key 3,", Key::Num3);
    click(&mut harness, Role::RadioButton, "GATE");
    click(&mut harness, Role::Button, "LOOP");
    click(&mut harness, Role::Button, "REVERSE");
    harness
        .get_by_role_and_label(Role::Slider, "RELEASE")
        .set_value_accesskit(0.01);
    harness.run();

    let a3 =
        |harness: &Harness<'static, App>| harness.state().project().pad(pad(Bank::A, 3)).settings;
    assert_eq!(a3(&harness).release, Release::new(0.01).expect("a release"));
    press_with(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(a3(&harness).release, Release::default(), "M1-AC-21: undo");
    assert!(a3(&harness).looping, "undo takes back only the release");
    press_with(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(
        a3(&harness).release,
        Release::new(0.01).expect("a release"),
        "redo"
    );

    let project = harness.state().project().clone();
    let group = ChokeGroup::new(1).expect("group 1 exists");
    assert_eq!(project.pad(pad(Bank::A, 1)).settings.choke_group, group);
    assert_eq!(project.pad(pad(Bank::A, 2)).settings.choke_group, group);
    let settings = project.pad(pad(Bank::A, 3)).settings;
    assert_eq!(settings.trigger_mode, TriggerMode::Gate);
    assert!(settings.looping && settings.reverse);

    // Save with ⌘S: the untitled Project asks where, and copies its Sources there.
    press_with(&mut harness, Modifiers::COMMAND, Key::S);
    for (name, original) in [("drums.wav", &drums_path), ("bass.wav", &bass_path)] {
        assert_eq!(
            std::fs::read(saved.join("sources").join(name)).expect("the saved copy"),
            std::fs::read(original).expect("the original"),
            "M1-AC-01: {name} is kept in the saved Project"
        );
    }
    project
}

/// The key sequence played on the reopened Project, as (buffer before which it
/// happens, what happens).
#[derive(Clone, Copy)]
enum Act {
    Press(Key),
    Down(Key),
    Up(Key),
    Stop(Key),
}

const SEQUENCE: [(usize, Act); 11] = [
    // A1 (Choke Group 1) and A4.
    (0, Act::Press(Key::Num1)),
    (0, Act::Press(Key::Num4)),
    // A2 chokes A1.
    (10, Act::Press(Key::Num2)),
    // A3, Gate, held for 100 buffers: 12 800 frames, two and a half passes.
    (12, Act::Down(Key::Num3)),
    // A2 again: Mono, so its Voice restarts.
    (20, Act::Press(Key::Num2)),
    // Bank B, whose empty B1 stays silent, and back to Bank A.
    (24, Act::Press(Key::ArrowRight)),
    (24, Act::Press(Key::Num1)),
    (24, Act::Press(Key::ArrowLeft)),
    // The bass on A6, and ⇧4 stops A4.
    (30, Act::Press(Key::W)),
    (30, Act::Stop(Key::Num4)),
    (112, Act::Up(Key::Num3)),
];
const BUFFERS: usize = 130;

/// Plays [`SEQUENCE`] and returns what the device played, at full velocity, frame by
/// frame.
fn play_sequence(harness: &mut Harness<'static, App>, device: &SimulatedDevice) -> Vec<[f32; 2]> {
    let mut frames = Vec::new();
    for buffer in 0..BUFFERS {
        for &(_, act) in SEQUENCE.iter().filter(|(at, _)| *at == buffer) {
            match act {
                Act::Press(key) => harness.key_press(key),
                Act::Down(key) => harness.key_down(key),
                Act::Up(key) => harness.key_up(key),
                Act::Stop(key) => harness.key_press_modifiers(Modifiers::SHIFT, key),
            }
            harness.run();
        }
        frames.extend(at_full_velocity(&device.render_buffer()));
    }
    frames
}

/// One Voice the spec fully determines: `source` read forwards from `from` for
/// `length` frames, starting at output frame `start`; from `fade` on it may be fading
/// out over [`FADE_FRAMES`], after which it is silent.
struct Voice<'a> {
    start: usize,
    from: u64,
    length: usize,
    fade: Option<usize>,
    source: &'a dyn Fn(u64) -> [f32; 2],
}

impl Voice<'_> {
    /// What the Voice plays at output frame `t`: a known frame, a frame fading out
    /// (anything between silence and it), or silence.
    fn at(&self, t: usize) -> ([f32; 2], [f32; 2]) {
        if t < self.start || t >= self.start + self.length {
            return ([0.0; 2], [0.0; 2]);
        }
        let frame = (self.source)(self.from + (t - self.start) as u64);
        match self.fade {
            Some(fade) if t >= fade + FADE_FRAMES => ([0.0; 2], [0.0; 2]),
            Some(fade) if t >= fade => ([0.0; 2], frame),
            _ => (frame, [0.0; 2]),
        }
    }
}

/// The spec's example scenario end to end. Checks, in order: M1-AC-01 (import and
/// copy), M1-AC-09 (tap Chops on consecutive Pads), M1-AC-07 and M1-AC-08 (a range
/// made into a Chop on the next empty Pad, snapped to zero crossings), M1-AC-21 (undo
/// and redo in the Play View), M1-AC-23 (saved and reopened equal), and on playback
/// M1-AC-11, M1-AC-12, M1-AC-16, M1-AC-17, M1-AC-18, M1-AC-20 and M1-AC-30.
#[test]
fn m1_verification_two_sources_chopped_saved_reopened_and_played_sound_as_the_spec_says() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let saved_folder = temp.path().join("Beat.s4mpler");
    let saved = build_and_save(temp.path(), &temp.path().join("Untitled"), &saved_folder);
    let bass_chop = chop_on(&saved, pad(Bank::A, 6)).expect("A6 holds the bass");

    // Reopen in a fresh app on a fresh device with ⌘O.
    let device = SimulatedDevice::new();
    let dialogs = dialogs(Some(saved_folder.clone()), None);
    let mut harness = start_app_with_dialogs(
        &device,
        &temp.path().join("Other"),
        Vec::new(),
        |_| dialogs,
        Box::new(|_| unreachable!("no untitled Project is damaged")),
    );
    press_with(&mut harness, Modifiers::COMMAND, Key::O);
    wait_until_loaded(&mut harness);
    assert_eq!(
        harness.state().project(),
        &saved,
        "M1-AC-23: reopened equal"
    );
    press_with(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        harness.state().project(),
        &saved,
        "opening a Project clears history"
    );
    show_view(&mut harness, "PLAY");

    let played = play_sequence(&mut harness, &device);

    let at = |buffer: usize| buffer * BUFFER_FRAMES;
    let tap = |n: u64| n * 40 * BUFFER_FRAMES as u64;
    let drums_source = |frame: u64| drums_frame(frame);
    let bass_source = |frame: u64| [bass(frame); 2];
    let voices = [
        // A1 from its start, choked by A2.
        Voice {
            start: 0,
            from: tap(1),
            length: 5_120,
            fade: Some(at(10)),
            source: &drums_source,
        },
        // A4, stopped by ⇧4.
        Voice {
            start: 0,
            from: tap(4),
            length: 5_120,
            fade: Some(at(30)),
            source: &drums_source,
        },
        // A2's first Voice, restarted.
        Voice {
            start: at(10),
            from: tap(2),
            length: 5_120,
            fade: Some(at(20)),
            source: &drums_source,
        },
        // A2's second Voice, played to its end.
        Voice {
            start: at(20),
            from: tap(2),
            length: 5_120,
            fade: None,
            source: &drums_source,
        },
        // The mono bass on both channels.
        Voice {
            start: at(30),
            from: bass_chop.start.0,
            length: (bass_chop.end.0 - bass_chop.start.0) as usize,
            fade: None,
            source: &bass_source,
        },
    ];

    // Every frame is the known Voices, plus whatever is fading, plus A3: its residue.
    let mut residue = Vec::with_capacity(played.len());
    for (t, frame) in played.iter().enumerate() {
        let mut known = [0.0_f32; 2];
        let mut fading = [0.0_f32; 2];
        for voice in &voices {
            let (sure, maybe) = voice.at(t);
            for c in 0..2 {
                known[c] += sure[c];
                fading[c] += maybe[c];
            }
        }
        residue.push(if fading == [0.0; 2] {
            Some([frame[0] - known[0], frame[1] - known[1]])
        } else {
            None
        });
    }

    let (a3_start, a3_release) = (at(12), at(112));
    for (t, rest) in residue.iter().enumerate() {
        if let Some(rest) = rest
            && !(a3_start..a3_release + TEN_MS + 1).contains(&t)
        {
            assert!(
                rest[0].abs() <= 1e-5 && rest[1].abs() <= 1e-5,
                "frame {t}: only the known Voices sound, {rest:?} is left over"
            );
        }
    }
    assert!(
        residue[..a3_start]
            .iter()
            .flatten()
            .all(|r| r[0].abs() <= 1e-5),
        "A3 is silent before key 3 goes down, and B1 is empty"
    );

    // A3 plays its Chop (drums 15 360–20 480) from its end to its start, again and
    // again: away from each joint, the residue is a drums frame, one lower each time,
    // with the right channel at half the left.
    let mut frames_of_scatter = vec![0_u64; SOURCE_FRAMES as usize];
    for frame in 0..SOURCE_FRAMES {
        frames_of_scatter[((frame * SCATTER) % SOURCE_FRAMES) as usize] = frame;
    }
    let (chop_start, chop_end) = (tap(3), tap(4));
    // A frame inside a crossfade mixes two drums frames and may read as some third
    // one by chance, so only runs of 16 or more consecutive frames count.
    let mut runs: Vec<(usize, usize, u64, u64)> = Vec::new();
    for (t, rest) in residue.iter().enumerate().take(a3_release).skip(a3_start) {
        let Some(frame) = rest
            .filter(|rest| (rest[1] - 0.5 * rest[0]).abs() <= 1e-5)
            .and_then(|rest| drums_frame_of(rest[0], &frames_of_scatter))
        else {
            continue;
        };
        match runs.last_mut() {
            Some((_, last_t, _, last)) if *last_t + 1 == t && *last == frame + 1 => {
                *last_t = t;
                *last = frame;
            }
            _ => runs.push((t, t, frame, frame)),
        }
    }
    runs.retain(|&(_, _, first, last)| first - last >= 15);
    let clear: usize = runs
        .iter()
        .map(|&(_, _, first, last)| (first - last + 1) as usize)
        .sum();
    let unclear = a3_release - a3_start - clear;
    let runs_summary: Vec<(u64, u64)> = runs
        .iter()
        .map(|&(_, _, first, last)| (first, last))
        .collect();
    // 12 800 frames: three passes, two joints. Each joint may blur at most the 10 ms
    // crossfade on either side of it; the choke fades of A1 and A2 blur 2 × 96 more.
    assert!(
        unclear <= 2 * 2 * TEN_MS + 2 * FADE_FRAMES,
        "only the joints and the fades of other Pads hide A3: {unclear} frames do; \
         runs {runs_summary:?}"
    );
    let joints = runs.windows(2).filter(|pair| pair[1].2 > pair[0].3).count();
    assert_eq!(
        joints, 2,
        "A3 jumps back to its end twice in two and a half passes: {runs_summary:?}"
    );
    let first = runs.first().expect("A3 sounds");
    assert_eq!(
        (first.0, first.2),
        (a3_start, chop_end - 1),
        "A3 starts in the buffer after key 3 goes down, from its Chop's last frame"
    );
    for &(_, _, first, last) in &runs {
        assert!(
            first < chop_end && last >= chop_start,
            "every run lies inside the Chop: {first}..{last}"
        );
    }

    let loudest = (a3_start..a3_release)
        .filter_map(|t| residue[t])
        .fold(0.0_f32, |peak, rest| peak.max(rest[0].abs()));
    assert!(
        loudest <= 0.25 * std::f32::consts::SQRT_2 + 1e-5,
        "an equal-power crossfade of two drums frames stays below √2 × 0.25: {loudest}"
    );

    // Key 3 goes up: A3 falls linearly to silence over its 10 ms release, from the
    // frame it was playing on.
    let &(_, last_t, _, last_frame) = runs.last().expect("A3 sounds");
    assert_eq!(last_t, a3_release - 1, "A3 plays until key 3 goes up");
    for k in 0..TEN_MS {
        let t = a3_release + k;
        let rest = residue[t].expect("nothing else fades here");
        let full = drums(last_frame - 1 - k as u64);
        let expected = full * (1.0 - k as f32 / TEN_MS as f32);
        assert!(
            (rest[0] - expected).abs() <= full / TEN_MS as f32 + 1e-5,
            "release frame {k}: {}, expected {expected}",
            rest[0]
        );
    }
    for (t, rest) in residue.iter().enumerate().skip(a3_release + TEN_MS + 1) {
        let rest = rest.expect("nothing else fades here");
        assert!(
            rest[0].abs() <= 1e-5,
            "frame {t}: A3 has finished its release"
        );
    }
}
