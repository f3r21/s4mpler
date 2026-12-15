//! Seam 4 of ADR-0010: new, open, save and save as of Project folders, the recovery
//! copy, the restore of untitled Projects on launch and missing Sources, in the app on a simulated audio device.

mod support;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::task::{Poll, Waker};
use std::time::{Duration, SystemTime};

use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::{App, MoveToTrash, ProjectDialogs, SaveChanges, TerminationReply};
use s4mpler_project::{
    Attack, Bank, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, Filter, FilterType,
    OpenProject, PadId, PadSettings, Pan, Project, Release, Resonance, Semitones, Source,
    SourceFrames, SourceId, TriggerMode, VoiceMode, Volume,
};
use support::{
    Dropped, SimulatedDevice, show_pad_settings, show_play_view, start_app_with_dialogs,
    start_app_with_termination_requests, untitled_folder, untitled_folders,
};

/// What the app's dialogs answer, in order, and what they were asked.
#[derive(Default)]
struct Script {
    /// Answers of the Open dialog.
    projects: VecDeque<Option<PathBuf>>,
    /// Answers of the Save As dialog.
    save_locations: VecDeque<Option<PathBuf>>,
    /// Answer to every offer to restore a recovery copy.
    restore: bool,
    /// The Project names the app offered to restore.
    restore_offers: Vec<String>,
    /// How often the Save As dialog opened.
    save_dialogs: usize,
    /// Answers to the question whether to save unsaved changes.
    save_changes: VecDeque<SaveChanges>,
    /// The Project names the app asked to save changes to.
    save_changes_asked: Vec<String>,
    /// Wakes the app once the question of a termination request, still open, is answered.
    open_question: Option<Waker>,
    /// The folder that stands in for the user's Trash; moving there fails without one.
    trash: Option<PathBuf>,
    /// Asks the app started last to quit, as macOS does.
    terminate: Option<mpsc::Sender<TerminationReply>>,
}

/// A move to the Trash that moves the folder into the one `script` names.
fn move_to_trash(script: &Rc<RefCell<Script>>) -> MoveToTrash {
    let script = Rc::clone(script);
    Box::new(move |folder: &Path| {
        let Some(trash) = script.borrow().trash.clone() else {
            // macOS quotes the folder's name, with or without its extension.
            let name = folder.file_name().expect("the folder has a name").display();
            let stem = folder.file_stem().expect("the folder has a name").display();
            anyhow::bail!("“{name}” can’t be moved because “{stem}” is locked");
        };
        std::fs::create_dir_all(&trash)?;
        let name = folder.file_name().expect("the folder has a name");
        Ok(std::fs::rename(folder, trash.join(name))?)
    })
}

/// Dialogs that answer from `script` and record what they were asked in it.
fn dialogs(script: &Rc<RefCell<Script>>) -> ProjectDialogs {
    let open = Rc::clone(script);
    let save = Rc::clone(script);
    let restore = Rc::clone(script);
    let save_changes = Rc::clone(script);
    let question = Rc::clone(script);
    ProjectDialogs {
        pick_project: Box::new(move || {
            open.borrow_mut()
                .projects
                .pop_front()
                .expect("the test prepares every answer of the Open dialog")
        }),
        pick_save_location: Box::new(move || {
            let mut script = save.borrow_mut();
            script.save_dialogs += 1;
            script
                .save_locations
                .pop_front()
                .expect("the test prepares every answer of the Save As dialog")
        }),
        offer_restore: Box::new(move |name: &str| {
            let mut script = restore.borrow_mut();
            script.restore_offers.push(name.to_owned());
            script.restore
        }),
        ask_to_save_changes: Box::new(move |name: &str| {
            let mut script = save_changes.borrow_mut();
            script.save_changes_asked.push(name.to_owned());
            script
                .save_changes
                .pop_front()
                .expect("the test scripts an answer to every question")
        }),
        // Stays open until the script has an answer.
        open_save_changes_question: Box::new(move |name: &str| {
            question
                .borrow_mut()
                .save_changes_asked
                .push(name.to_owned());
            let script = Rc::clone(&question);
            Box::pin(std::future::poll_fn(move |task| {
                let mut script = script.borrow_mut();
                match script.save_changes.pop_front() {
                    Some(answer) => Poll::Ready(answer),
                    None => {
                        script.open_question = Some(task.waker().clone());
                        Poll::Pending
                    }
                }
            }))
        }),
    }
}

/// The app on `device` with its untitled Projects in `untitled`, the Import dialog
/// picking `picked`, and the Project dialogs answering from `script`.
fn start(
    device: &SimulatedDevice,
    untitled: &Path,
    picked: Vec<PathBuf>,
    script: &Rc<RefCell<Script>>,
) -> Harness<'static, App> {
    let (dialogs, trash) = (dialogs(script), move_to_trash(script));
    let (terminate, requests) = mpsc::channel();
    script.borrow_mut().terminate = Some(terminate);
    start_app_with_termination_requests(device, untitled, picked, |_| dialogs, trash, requests)
}

fn press(harness: &mut Harness<'_, App>, modifiers: egui::Modifiers, key: egui::Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

/// Opens `folder` with ⌘O.
fn open(harness: &mut Harness<'_, App>, script: &Rc<RefCell<Script>>, folder: &Path) {
    script
        .borrow_mut()
        .projects
        .push_back(Some(folder.to_owned()));
    press(harness, egui::Modifiers::COMMAND, egui::Key::O);
}

/// Stops the app's clock at `seconds`: every frame from now on happens at that time.
/// Without it, each frame of the harness moves the clock on by a quarter second.
fn set_clock(harness: &mut Harness<'_, App>, seconds: f64) {
    harness.input_mut().time = Some(seconds);
    harness.run();
}

/// The bytes of a 16-bit mono WAV file holding `frames` frames of a 441 Hz sine at
/// 44.1 kHz, scaled by `level`.
fn wav_bytes(frames: u32, level: f32) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut bytes, spec).expect("the test WAV is written");
    for frame in 0..frames {
        let phase = std::f32::consts::TAU * 441.0 * frame as f32 / 44_100.0;
        let sample = (phase.sin() * 16_000.0 * level) as i16;
        writer
            .write_sample(sample)
            .expect("the test WAV is written");
    }
    writer.finalize().expect("the test WAV is written");
    bytes.into_inner()
}

/// Writes a Project into `folder` with one Source per entry of `files` (name, frames),
/// copied into its `sources/` folder, a Chop of each Source, and Pad Settings that
/// differ on every one of the 64 Pads. Returns the saved Project.
fn write_project(folder: &Path, files: &[(&str, u32)]) -> Project {
    let mut open = OpenProject::new(Project::new());
    std::fs::create_dir_all(folder.join("sources")).expect("the sources folder is created");
    for (id, &(name, frames)) in (0_u32..).zip(files) {
        let bytes = wav_bytes(frames, 1.0);
        std::fs::write(folder.join("sources").join(name), &bytes).expect("the Source is written");
        let content_hash = ContentHash(s4mpler_media::content_hash(&bytes));
        open.apply(Edit::AddSource(Source {
            id: SourceId(id),
            file_name: name.to_owned(),
            content_hash,
            sample_rate: 44_100,
            channels: Channels::Mono,
            length: SourceFrames(u64::from(frames)),
        }))
        .expect("the Source is added");
        let first = PadId::new(Bank::A, 1).expect("a Pad");
        open.apply(Edit::CreateChop {
            chop: Chop {
                source: SourceId(id),
                start: SourceFrames(100),
                end: SourceFrames(u64::from(frames) - 100),
            },
            selected: first,
            bank: Bank::A,
        })
        .expect("the Chop is created");
    }
    for (n, pad) in (0_i8..).zip(PadId::all()) {
        let settings = PadSettings {
            volume: if n == 0 {
                Volume::SILENT
            } else {
                Volume::new(-f32::from(n) / 4.0).expect("a volume")
            },
            pan: Pan::new(n - 32).expect("a pan"),
            semitones: Semitones::new(n % 24).expect("semitones"),
            cents: Cents::new(-n).expect("cents"),
            attack: Attack::new(f32::from(n) / 64.0).expect("an attack"),
            release: Release::new(f32::from(n) / 16.0).expect("a release"),
            filter: Filter {
                filter_type: match n % 3 {
                    0 => FilterType::Off,
                    1 => FilterType::LowPass,
                    _ => FilterType::HighPass,
                },
                cutoff: Cutoff::new(100.0 + 300.0 * f32::from(n)).expect("a cutoff"),
                resonance: Resonance::new(f32::from(n) * 1.5).expect("a resonance"),
            },
            reverse: n % 2 == 1,
            looping: n % 4 >= 2,
            trigger_mode: if n % 5 == 0 {
                TriggerMode::Gate
            } else {
                TriggerMode::OneShot
            },
            voice_mode: if n % 7 == 0 {
                VoiceMode::Poly
            } else {
                VoiceMode::Mono
            },
            choke_group: ChokeGroup::new(n.unsigned_abs() % 9).expect("a Choke Group"),
        };
        open.apply(Edit::SetPadSettings { pad, settings })
            .expect("the Pad Settings are set");
    }
    open.save(folder).expect("the Project is saved");
    open.project().clone()
}

fn label_exists(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.query_by_label(label).is_some()
}

#[test]
fn m1_ac_23_a_project_opened_saved_as_and_reopened_is_equal() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let original = temp.path().join("Beat.s4mpler");
    let saved = write_project(&original, &[("break.wav", 4_410), ("vox.wav", 8_820)]);
    let copy = temp.path().join("Beat copy.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);

    open(&mut harness, &script, &original);
    assert_eq!(harness.state().project(), &saved, "the opened Project");
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(copy.clone()));
    press(
        &mut harness,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::S,
    );

    let script = Rc::new(RefCell::new(Script::default()));
    let mut reopened = start(
        &device,
        &temp.path().join("Other.s4mpler"),
        Vec::new(),
        &script,
    );
    open(&mut reopened, &script, &copy);
    assert_eq!(reopened.state().project(), &saved, "the reopened Project");
    for name in ["break.wav", "vox.wav"] {
        assert_eq!(
            std::fs::read(copy.join("sources").join(name)).expect("the copied Source"),
            std::fs::read(original.join("sources").join(name)).expect("the original Source"),
            "{name} is copied byte for byte"
        );
    }
    assert!(label_exists(
        &reopened,
        "break.wav, 0:00 · 44.1 kHz · mono · 1 Chop"
    ));
    // 4 210 frames at 44.1 kHz, and 8 620: the Pads play the reopened Chops.
    assert!(label_exists(
        &reopened,
        "Pad A1, key 1, Chop 95 ms Gate · Poly"
    ));
    assert!(label_exists(
        &reopened,
        "Pad A2, key 2, Chop 195 ms Rev · Choke 1"
    ));
}

#[test]
fn m1_ac_23_command_s_asks_where_only_the_first_time_and_saves_the_import() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("kick.wav");
    std::fs::write(&wav, wav_bytes(4_410, 1.0)).expect("the WAV is written");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    assert_eq!(script.borrow().save_dialogs, 1, "the first save asks where");
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    assert_eq!(script.borrow().save_dialogs, 1, "a later save doesn't ask");

    let loaded = OpenProject::load(&target).expect("the saved Project loads");
    assert_eq!(loaded.project(), harness.state().project());
    let names: Vec<&str> = loaded
        .project()
        .sources()
        .iter()
        .map(|source| source.file_name.as_str())
        .collect();
    assert_eq!(names, ["kick.wav", "kick 2.wav"]);
    assert!(target.join("sources/kick 2.wav").exists());
}

#[test]
fn m1_ac_23_command_n_starts_an_empty_project() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let original = temp.path().join("Beat.s4mpler");
    write_project(&original, &[("break.wav", 4_410)]);
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
    open(&mut harness, &script, &original);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(harness.state().project(), &Project::new());
    assert!(!label_exists(
        &harness,
        "break.wav, 0:00 · 44.1 kHz · mono · 1 Chop"
    ));
}

#[test]
fn m1_ac_23_a_folder_without_a_project_is_refused_with_a_message() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let empty = temp.path().join("Nothing.s4mpler");
    std::fs::create_dir_all(&empty).expect("the folder is created");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);

    open(&mut harness, &script, &empty);

    assert!(label_exists(
        &harness,
        "Nothing.s4mpler can't be opened: it holds no project.json."
    ));
    assert_eq!(harness.state().project(), &Project::new());
}

#[test]
fn a_project_of_a_newer_version_is_refused_with_a_message_that_names_both_versions() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let newer = temp.path().join("Newer.s4mpler");
    std::fs::create_dir_all(&newer).expect("the folder is created");
    std::fs::write(newer.join("project.json"), r#"{"schema_version": 999}"#)
        .expect("project.json is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);

    open(&mut harness, &script, &newer);

    assert!(label_exists(
        &harness,
        "Newer.s4mpler can't be opened: its project.json has schema version 999; \
         this s4mpler reads up to version 2."
    ));
    assert_eq!(harness.state().project(), &Project::new());
}

#[test]
fn importing_a_source_is_refused_with_a_message_when_no_id_is_left() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    std::fs::create_dir_all(folder.join("sources")).expect("the sources folder is created");
    let bytes = wav_bytes(4_410, 1.0);
    std::fs::write(folder.join("sources/break.wav"), &bytes).expect("the Source is written");
    let mut saved = OpenProject::new(Project::new());
    saved
        .apply(Edit::AddSource(Source {
            id: SourceId(4_294_967_294),
            file_name: "break.wav".to_owned(),
            content_hash: ContentHash(s4mpler_media::content_hash(&bytes)),
            sample_rate: 44_100,
            channels: Channels::Mono,
            length: SourceFrames(4_410),
        }))
        .expect("the Source is added");
    saved.save(&folder).expect("the Project is saved");
    let picked = temp.path().join("vox.wav");
    std::fs::write(&picked, wav_bytes(4_410, 0.5)).expect("the file is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start(&device, &untitled, vec![picked], &script);
    open(&mut harness, &script, &folder);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);

    let full = harness.state().project().clone();
    assert_eq!(full.sources().len(), 2);
    assert_eq!(full.sources()[1].id, SourceId(4_294_967_295));
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    let loaded = OpenProject::load(&folder).expect("the saved Project loads");
    assert_eq!(loaded.project(), &full);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);

    harness
        .get_by_label("vox.wav can't be imported: no id is left for a new Source in this Project.");
    assert_eq!(harness.state().project(), &full);
    let copies = std::fs::read_dir(folder.join("sources")).expect("sources/ is readable");
    assert_eq!(copies.count(), 2, "the refused file is not copied");
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(
        harness.state().project(),
        saved.project(),
        "undo takes back the import before the refused one"
    );
}

#[test]
fn m1_ac_24_an_open_project_writes_a_recovery_copy_every_60_s() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let recovery = folder.join(".recovery/project.json");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, &script, &folder);
    // What the recovery copy holds, read as a saved Project.
    let recovered = || {
        let written = std::fs::read_to_string(&recovery).expect("a recovery copy");
        let check = temp.path().join("Check.s4mpler");
        std::fs::create_dir_all(&check).expect("the folder is created");
        std::fs::write(check.join("project.json"), written).expect("the copy is written");
        OpenProject::load(&check)
            .expect("the recovery copy is a project.json")
            .project()
            .clone()
    };

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_059.0);
    assert!(!recovery.exists(), "no recovery copy before 60 s");
    set_clock(&mut harness, 1_060.0);
    let edited = harness.state().project().clone();
    assert_ne!(edited, saved);
    assert_eq!(recovered(), edited, "the recovery copy after 60 s");

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_119.0);
    assert_eq!(recovered(), edited, "no new recovery copy before 120 s");
    set_clock(&mut harness, 1_120.0);
    assert_eq!(
        recovered(),
        *harness.state().project(),
        "the recovery copy after 120 s"
    );
    assert_eq!(harness.state().project().sources().len(), 3);
    assert_eq!(
        OpenProject::load(&folder)
            .expect("the saved Project")
            .project(),
        &saved,
        "the recovery copy leaves project.json alone"
    );
}

#[test]
fn m1_ac_24_opening_a_project_with_a_newer_recovery_copy_offers_to_restore_it() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut crashed = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut crashed, 1_000.0);
    open(&mut crashed, &script, &folder);
    press(&mut crashed, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut crashed, 1_060.0);
    let edited = crashed.state().project().clone();
    drop(crashed);
    assert!(script.borrow().restore_offers.is_empty());

    let declined = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("A"), Vec::new(), &declined);
    open(&mut harness, &declined, &folder);
    assert_eq!(declined.borrow().restore_offers, ["Beat"]);
    assert_eq!(
        harness.state().project(),
        &saved,
        "declined: the saved Project"
    );

    let accepted = Rc::new(RefCell::new(Script {
        restore: true,
        ..Script::default()
    }));
    let mut harness = start(&device, &temp.path().join("B"), Vec::new(), &accepted);
    open(&mut harness, &accepted, &folder);
    assert_eq!(accepted.borrow().restore_offers, ["Beat"]);
    assert_eq!(
        harness.state().project(),
        &edited,
        "accepted: the recovery copy"
    );
    assert!(label_exists(
        &harness,
        "snare.wav, 0:00 · 44.1 kHz · mono · 0 Chops"
    ));

    // Saving makes project.json the newest state again: no more offer.
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    let after_save = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("C"), Vec::new(), &after_save);
    open(&mut harness, &after_save, &folder);
    assert!(after_save.borrow().restore_offers.is_empty());
    assert_eq!(harness.state().project(), &edited);
}

#[test]
fn m1_ac_25_missing_and_changed_sources_are_marked_and_the_rest_stays_editable() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(
        &folder,
        &[
            ("break.wav", 4_410),
            ("vox.wav", 8_820),
            ("pad.wav", 13_230),
        ],
    );
    std::fs::remove_file(folder.join("sources/vox.wav")).expect("vox.wav is removed");
    std::fs::write(folder.join("sources/pad.wav"), b"abc").expect("pad.wav is replaced");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);

    open(&mut harness, &script, &folder);

    assert_eq!(harness.state().project(), &saved, "the whole Project opens");
    assert!(label_exists(
        &harness,
        "break.wav, 0:00 · 44.1 kHz · mono · 1 Chop"
    ));
    assert!(label_exists(&harness, "vox.wav, Missing from sources/"));
    assert!(label_exists(
        &harness,
        "pad.wav, Changed since it was imported"
    ));
    assert!(label_exists(
        &harness,
        "vox.wav is missing from sources/; its Chops can't play."
    ));
    assert!(label_exists(
        &harness,
        "pad.wav has changed since it was imported; its Chops can't play."
    ));
    // The Pads of their Chops show the Source missing, not empty.
    for pad in ["Pad A2, key 2, Chop ", "Pad A3, key 3, Chop "] {
        let label = harness
            .get_by_label_contains(pad)
            .accesskit_node()
            .label()
            .unwrap_or_default();
        assert!(
            label.ends_with(", Source missing"),
            "{pad}…: shows its Source missing, as {label:?}"
        );
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    let reloaded = OpenProject::load(&folder).expect("the saved Project loads");
    assert_eq!(
        reloaded.project().sources().len(),
        4,
        "missing Sources are kept"
    );
    assert_eq!(reloaded.project(), harness.state().project());
    assert!(label_exists(
        &harness,
        "snare.wav, 0:00 · 44.1 kHz · mono · 0 Chops"
    ));
}

/// The app with its untitled Projects in `untitled`, after importing one WAV with ⌘I: a
/// Project with unsaved changes. Returns the edited Project too.
fn start_with_unsaved_import(
    device: &SimulatedDevice,
    untitled: &Path,
    files: &Path,
    script: &Rc<RefCell<Script>>,
) -> (Harness<'static, App>, Project) {
    let wav = files.join("kick.wav");
    std::fs::write(&wav, wav_bytes(4_410, 1.0)).expect("the WAV is written");
    let mut harness = start(device, untitled, vec![wav], script);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    let edited = harness.state().project().clone();
    assert_eq!(edited.sources().len(), 1, "the import is an unsaved change");
    (harness, edited)
}

#[test]
fn unsaved_changes_cancel_leaves_the_project_and_its_history_after_new() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(harness.state().project(), &edited, "the Project is kept");
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(
        harness.state().project(),
        &Project::new(),
        "the history is kept: undo takes the import back"
    );
}

#[test]
fn unsaved_changes_dont_save_opens_the_picked_project_without_saving() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let other = temp.path().join("Beat.s4mpler");
    let saved = write_project(&other, &[("break.wav", 4_410)]);
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    open(&mut harness, &script, &other);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(
        harness.state().project(),
        &saved,
        "the picked Project opens"
    );
    assert_eq!(script.borrow().save_dialogs, 0, "nothing is saved");
    assert!(
        untitled_folders(&untitled).is_empty(),
        "the untitled Project is deleted"
    );
}

#[test]
fn unsaved_changes_save_on_an_untitled_project_saves_as_then_starts_the_new_one() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(Some(target.clone()));
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_dialogs, 1, "Save acts as Save As");
    assert_eq!(
        OpenProject::load(&target)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
    assert_eq!(
        harness.state().project(),
        &Project::new(),
        "then New goes on"
    );
}

#[test]
fn unsaved_changes_cancelling_save_as_cancels_the_new_project() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(None);
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_dialogs, 1);
    assert_eq!(harness.state().project(), &edited, "the Project is kept");
}

/// The Hit of a Gate Pad is recorded when it is released, so until then only the held key
/// tells of it.
#[test]
fn unsaved_changes_include_a_gate_pad_held_during_overdub_and_save_records_it() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let beat = temp.path().join("Beat.s4mpler");
    let saved = write_project(&beat, &[("break.wav", 4_410)]);
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
    open(&mut harness, &script, &beat);
    show_play_view(&mut harness);
    // Playback keeps `Harness::run` from ending.
    let play = |harness: &mut Harness<'_, App>, buffers: usize| {
        for _ in 0..buffers {
            device.render_buffer();
            harness.step();
        }
    };
    harness.key_press(egui::Key::Space);
    play(&mut harness, 10);
    harness.key_press(egui::Key::Enter);
    play(&mut harness, 10);
    // Pad A1 is in Gate mode.
    harness.key_down(egui::Key::Num1);
    play(&mut harness, 10);
    assert_eq!(harness.state().project(), &saved, "no edit yet");

    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Save);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    for _ in 0..4 {
        harness.step();
    }

    assert_eq!(script.borrow().save_changes_asked, ["Beat"]);
    assert_eq!(harness.state().project(), &Project::new(), "New goes on");
    let stored = OpenProject::load(&beat).expect("the saved Project loads");
    let hits = &stored.project().patterns()[0].hits;
    assert_eq!(hits.len(), 1, "the Hit is saved");
}

#[test]
fn unsaved_changes_save_on_an_opened_project_saves_in_place_then_opens() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let beat = temp.path().join("Beat.s4mpler");
    write_project(&beat, &[("break.wav", 4_410)]);
    let other = temp.path().join("Other.s4mpler");
    let other_saved = write_project(&other, &[("vox.wav", 8_820)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    open(&mut harness, &script, &beat);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    let edited = harness.state().project().clone();
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Save);

    open(&mut harness, &script, &other);

    assert_eq!(script.borrow().save_changes_asked, ["Beat"]);
    assert_eq!(script.borrow().save_dialogs, 0, "Save doesn't ask where");
    assert_eq!(
        OpenProject::load(&beat)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
    assert_eq!(harness.state().project(), &other_saved, "then Open goes on");
}

#[test]
fn unsaved_changes_an_edit_undone_back_to_the_saved_state_doesnt_ask() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let beat = temp.path().join("Beat.s4mpler");
    write_project(&beat, &[("break.wav", 4_410)]);
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);

    open(&mut harness, &script, &beat);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert!(script.borrow().save_changes_asked.is_empty());
    assert_eq!(harness.state().project(), &Project::new());
}

#[test]
fn unsaved_changes_a_saved_project_doesnt_ask() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert!(script.borrow().save_changes_asked.is_empty());
    assert_eq!(harness.state().project(), &Project::new());
}

/// Clicks the window's close button: one frame with the close request.
fn click_close_button(harness: &mut Harness<'_, App>) {
    harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    harness.step();
}

/// Whether the app answered the last frame's close request by cancelling it.
fn close_cancelled(harness: &Harness<'_, App>) -> bool {
    harness.output().viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::CancelClose)
}

#[test]
fn unsaved_changes_quit_asks_and_cancel_keeps_the_app_running() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert!(!harness.state().is_quitting());
    assert_eq!(harness.state().project(), &edited);
}

#[test]
fn unsaved_changes_quit_with_dont_save_quits_without_saving() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert!(harness.state().is_quitting());
    assert_eq!(script.borrow().save_changes_asked.len(), 1, "asked once");
    assert!(
        untitled_folders(&untitled).is_empty(),
        "the untitled Project is deleted"
    );
    // The close the quit asks for goes through without asking again.
    click_close_button(&mut harness);
    assert!(!close_cancelled(&harness));
    assert_eq!(script.borrow().save_changes_asked.len(), 1, "asked once");
}

#[test]
fn unsaved_changes_the_close_button_asks_and_cancel_keeps_the_window() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    click_close_button(&mut harness);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert!(close_cancelled(&harness));
    assert!(!harness.state().is_quitting());
    assert_eq!(harness.state().project(), &edited);
}

#[test]
fn unsaved_changes_the_close_button_with_save_saves_then_closes() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(Some(target.clone()));
    }

    click_close_button(&mut harness);

    assert!(!close_cancelled(&harness));
    assert!(harness.state().is_quitting());
    assert_eq!(
        OpenProject::load(&target)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
}

#[test]
fn unsaved_changes_quit_and_close_without_unsaved_changes_dont_ask() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);

    click_close_button(&mut harness);
    assert!(!close_cancelled(&harness));
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert!(script.borrow().save_changes_asked.is_empty());
    assert!(harness.state().is_quitting());
}

/// Sends the app the request macOS makes for Quit in the Dock menu, logout, restart and
/// shutdown. Returns where its replies land: `true` lets macOS quit the app.
fn request_termination(script: &Rc<RefCell<Script>>) -> Rc<RefCell<Vec<bool>>> {
    let replies = Rc::new(RefCell::new(Vec::new()));
    let reply = Rc::clone(&replies);
    script
        .borrow()
        .terminate
        .as_ref()
        .expect("the app was started")
        .send(Box::new(move |quit| reply.borrow_mut().push(quit)))
        .expect("the app is running");
    replies
}

#[test]
fn unsaved_changes_a_termination_request_asks_and_cancel_stops_it() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .extend([SaveChanges::Cancel, SaveChanges::DontSave]);

    let replies = request_termination(&script);
    harness.run();

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(*replies.borrow(), [false], "macOS is told not to quit");
    assert!(!harness.state().is_quitting());
    assert_eq!(harness.state().project(), &edited);

    // The next request asks again.
    let replies = request_termination(&script);
    harness.run();
    assert_eq!(script.borrow().save_changes_asked.len(), 2);
    assert_eq!(*replies.borrow(), [true]);
}

#[test]
fn unsaved_changes_a_termination_request_with_dont_save_leaves_no_recovery_copy() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let recovery = folder.join(".recovery/project.json");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, &script, &folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    assert!(recovery.exists(), "the edit has a recovery copy");
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    let replies = request_termination(&script);
    harness.run();

    assert_eq!(script.borrow().save_changes_asked, ["Beat"]);
    assert_eq!(*replies.borrow(), [true], "macOS goes on");
    assert!(harness.state().is_quitting());
    // Frames until macOS ends the app, past the next recovery copy's time, write none.
    set_clock(&mut harness, 1_200.0);
    assert!(!recovery.exists(), "the recovery copy is removed");
    assert_eq!(
        OpenProject::load(&folder)
            .expect("the Project loads")
            .project(),
        &saved,
        "nothing is saved"
    );
}

#[test]
fn unsaved_changes_a_termination_request_with_save_saves_as_then_quits() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(Some(target.clone()));
    }

    let replies = request_termination(&script);
    harness.run();

    assert_eq!(script.borrow().save_dialogs, 1, "Save acts as Save As");
    assert_eq!(*replies.borrow(), [true], "macOS goes on");
    assert!(harness.state().is_quitting());
    assert_eq!(
        OpenProject::load(&target)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
}

#[test]
fn unsaved_changes_a_cancelled_save_as_or_a_failed_save_stops_a_termination_request() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let file = temp.path().join("file");
    std::fs::write(&file, "not a folder").expect("the file is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    // The Save As dialog is cancelled, then picks a place where no folder can be made.
    for location in [None, Some(file.join("Kicks.s4mpler"))] {
        {
            let mut script = script.borrow_mut();
            script.save_changes.push_back(SaveChanges::Save);
            script.save_locations.push_back(location.clone());
        }

        let replies = request_termination(&script);
        harness.run();

        assert_eq!(*replies.borrow(), [false], "saving to {location:?}");
        assert!(!harness.state().is_quitting());
        assert_eq!(harness.state().project(), &edited);
    }
    assert_eq!(script.borrow().save_dialogs, 2);
}

#[test]
fn unsaved_changes_a_termination_request_with_save_on_an_opened_project_saves_in_place() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    open(&mut harness, &script, &folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    let edited = harness.state().project().clone();
    script
        .borrow_mut()
        .save_changes
        .extend([SaveChanges::Save, SaveChanges::Save]);
    let on_disk = || {
        OpenProject::load(&folder)
            .expect("the Project loads")
            .project()
            .clone()
    };
    let allow = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode))
            .expect("the permissions are set");
    };

    // The save fails in a folder that can't be written: macOS is told not to quit.
    allow(0o500);
    let replies = request_termination(&script);
    harness.run();
    allow(0o700);

    assert_eq!(*replies.borrow(), [false], "a failed save stops the quit");
    assert!(!harness.state().is_quitting());
    assert!(
        harness
            .query_by_label_contains("Beat.s4mpler can't be saved: ")
            .is_some(),
        "the message names the Project that can't be saved"
    );
    assert_eq!(harness.state().project(), &edited, "the edit is kept");
    assert_eq!(on_disk(), saved, "nothing is saved");

    // The next request asks again, and the save succeeds.
    let replies = request_termination(&script);
    harness.run();

    assert_eq!(*replies.borrow(), [true], "macOS goes on");
    assert!(harness.state().is_quitting());
    assert_eq!(on_disk(), edited);
    assert_eq!(script.borrow().save_changes_asked, ["Beat", "Beat"]);
    assert_eq!(script.borrow().save_dialogs, 0, "Save doesn't ask where");
}

#[test]
fn unsaved_changes_a_termination_request_without_unsaved_changes_doesnt_ask() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);

    let replies = request_termination(&script);
    harness.run();

    assert!(script.borrow().save_changes_asked.is_empty());
    assert_eq!(*replies.borrow(), [true]);
    assert!(harness.state().is_quitting());
}

/// eframe runs no `ui` for a minimized or covered window, only `logic`: a logout must not
/// wait there for an answer.
#[test]
fn unsaved_changes_a_termination_request_asks_while_the_window_is_hidden() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    let replies = request_termination(&script);
    let ctx = harness.ctx.clone();
    let _ = ctx.run_logic(&egui::RawInput::default(), |ctx| {
        let mut frame = eframe::Frame::_new_kittest();
        eframe::App::logic(harness.state_mut(), ctx, &mut frame);
    });

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(*replies.borrow(), [false]);
}

/// The question stays open while the app runs on, so that its window can show behind it:
/// until it is answered, no command discards the changes or opens another dialog.
#[test]
fn unsaved_changes_the_question_of_a_termination_request_doesnt_block_the_app() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);

    let replies = request_termination(&script);
    harness.run();
    for key in [egui::Key::N, egui::Key::O, egui::Key::S, egui::Key::Q] {
        press(&mut harness, egui::Modifiers::COMMAND, key);
    }
    click_close_button(&mut harness);

    assert!(close_cancelled(&harness));
    assert_eq!(script.borrow().save_changes_asked, ["Untitled"], "once");
    assert!(replies.borrow().is_empty(), "macOS waits for the answer");
    assert!(!harness.state().is_quitting());
    assert_eq!(harness.state().project(), &edited);

    harness.run();
    let woken = Arc::new(AtomicBool::new(false));
    harness.ctx.set_request_repaint_callback({
        let woken = Arc::clone(&woken);
        move |info| {
            if info.delay.is_zero() {
                woken.store(true, Ordering::Relaxed);
            }
        }
    });
    let question = {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::DontSave);
        script.open_question.take().expect("the app waits")
    };
    question.wake();
    assert!(
        woken.load(Ordering::Relaxed),
        "the answer wakes the idle app"
    );
    harness.run();

    assert_eq!(*replies.borrow(), [true]);
    assert!(harness.state().is_quitting());
}

#[test]
fn unsaved_changes_a_restored_recovery_copy_asks_before_new() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let crashed_script = Rc::new(RefCell::new(Script::default()));
    let mut crashed = start(
        &device,
        &temp.path().join("Untitled"),
        vec![wav],
        &crashed_script,
    );
    set_clock(&mut crashed, 1_000.0);
    open(&mut crashed, &crashed_script, &folder);
    press(&mut crashed, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut crashed, 1_060.0);
    let edited = crashed.state().project().clone();
    drop(crashed);
    let script = Rc::new(RefCell::new(Script {
        restore: true,
        ..Script::default()
    }));
    let mut harness = start(&device, &temp.path().join("A"), Vec::new(), &script);
    open(&mut harness, &script, &folder);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Beat"]);
    assert_eq!(harness.state().project(), &edited);
}

#[test]
fn unsaved_changes_a_fader_drag_in_progress_counts_as_unsaved() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);
    show_pad_settings(&mut harness);
    let start = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(start));
    harness.run();
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    harness.event(egui::Event::PointerMoved(start - egui::vec2(80.0, 0.0)));
    harness.run();

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    let a1 = PadId::new(Bank::A, 1).expect("a Pad");
    assert_eq!(
        harness.state().project().pad(a1).settings,
        PadSettings::default(),
        "Cancel leaves the Project: the drag is not an edit yet"
    );
    // The drag goes on and ends as one edit: one undo takes it back.
    harness.event(egui::Event::PointerButton {
        pos: start - egui::vec2(80.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert!(harness.state().project().pad(a1).settings.volume.decibels() < -3.0);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(
        harness.state().project().pad(a1).settings,
        PadSettings::default(),
        "the drag is one edit"
    );
}

#[test]
fn unsaved_changes_save_during_a_fader_drag_saves_the_dragged_value() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(Some(target.clone()));
    }
    show_pad_settings(&mut harness);
    let start = harness
        .get_by_role_and_label(Role::Slider, "VOLUME")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(start));
    harness.run();
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    harness.event(egui::Event::PointerMoved(start - egui::vec2(80.0, 0.0)));
    harness.run();

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    let a1 = PadId::new(Bank::A, 1).expect("a Pad");
    let saved = OpenProject::load(&target).expect("the saved Project loads");
    assert!(
        saved.project().pad(a1).settings.volume.decibels() < -3.0,
        "the dragged volume is saved"
    );
}

#[test]
fn unsaved_changes_a_hit_drag_in_progress_counts_as_unsaved_and_ends_with_the_project() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
    let velocities = |harness: &Harness<'static, App>| {
        let hits = harness.state().project().patterns()[0].hits.iter();
        hits.map(|hit| hit.velocity.get()).collect::<Vec<_>>()
    };
    // A saved Project with one Hit, at velocity 100.
    harness.get_by_label("Grid").focus();
    harness.run();
    press(&mut harness, egui::Modifiers::NONE, egui::Key::Space);
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    assert_eq!(velocities(&harness), [100]);

    let from = harness.get_by_label("Hit A1 1.1.1").rect().center();
    let button = |harness: &mut Harness<'static, App>, pos, pressed| {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    };
    harness.event(egui::Event::PointerMoved(from));
    harness.run();
    button(&mut harness, from, true);
    harness.event(egui::Event::PointerMoved(from + egui::vec2(0.0, 40.0)));
    harness.run();
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    // The Project that opens, the same one again, has a Hit in the same place.
    open(&mut harness, &script, &target);

    assert_eq!(script.borrow().save_changes_asked, ["Kicks"]);
    let on = from + egui::vec2(0.0, 60.0);
    harness.event(egui::Event::PointerMoved(on));
    harness.run();
    button(&mut harness, on, false);
    assert_eq!(
        velocities(&harness),
        [100],
        "the drag ended with the old one"
    );
}

/// Presses (`true`) or releases the primary button at `pos`.
fn pointer_button(harness: &mut Harness<'_, App>, pos: egui::Pos2, pressed: bool) {
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
}

fn pointer_to(harness: &mut Harness<'_, App>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.run();
}

/// New and Open during a drag of a Fader, answered with Don't Save, leave the Project that
/// opens as it is (#143).
#[test]
fn unsaved_changes_dont_save_during_a_fader_drag_doesnt_change_the_project_that_opens() {
    for key in [egui::Key::N, egui::Key::O] {
        let temp = tempfile::tempdir().expect("a temporary folder");
        let folder = temp.path().join("Beat.s4mpler");
        let project = write_project(&folder, &[]);
        let device = SimulatedDevice::new();
        let script = Rc::new(RefCell::new(Script::default()));
        let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
        show_pad_settings(&mut harness);
        let start = harness
            .get_by_role_and_label(Role::Slider, "VOLUME")
            .rect()
            .center();
        pointer_to(&mut harness, start);
        pointer_button(&mut harness, start, true);
        pointer_to(&mut harness, start - egui::vec2(40.0, 0.0));
        {
            let mut script = script.borrow_mut();
            script.save_changes.push_back(SaveChanges::DontSave);
            script.projects.push_back(Some(folder.clone()));
        }

        press(&mut harness, egui::Modifiers::COMMAND, key);
        // Open shows the Chop View; the drag must not go on in the Play View either.
        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Num1);
        let end = start - egui::vec2(80.0, 0.0);
        pointer_to(&mut harness, end);
        pointer_button(&mut harness, end, false);

        assert_eq!(script.borrow().save_changes_asked, ["Untitled"], "{key:?}");
        let expected = if key == egui::Key::N {
            Project::new()
        } else {
            project
        };
        assert_eq!(harness.state().project(), &expected, "{key:?}");
    }
}

/// New, Open and Quit while a control is still held, its value dragged away and back to where
/// it began, have nothing to ask about.
#[test]
fn unsaved_changes_a_drag_back_to_where_it_began_doesnt_ask() {
    for name in [
        "VOLUME",
        "Tempo",
        "Metronome volume",
        "Swing",
        "Hit A1 1.1.1",
    ] {
        for key in [egui::Key::N, egui::Key::O, egui::Key::Q] {
            let temp = tempfile::tempdir().expect("a temporary folder");
            let target = temp.path().join("Kicks.s4mpler");
            let device = SimulatedDevice::new();
            let script = Rc::new(RefCell::new(Script::default()));
            let mut harness = start(&device, &temp.path().join("Untitled"), Vec::new(), &script);
            // A saved Project with one Hit.
            harness.get_by_label("Grid").focus();
            harness.run();
            press(&mut harness, egui::Modifiers::NONE, egui::Key::Space);
            if name == "VOLUME" {
                show_pad_settings(&mut harness);
                // A value that its place on the track, an f32, gives back only nearly.
                harness
                    .get_by_role_and_label(Role::TextInput, name)
                    .set_text_value_accesskit("-3.3");
                harness.run();
            }
            script
                .borrow_mut()
                .save_locations
                .push_back(Some(target.clone()));
            press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
            let control = if name == "VOLUME" {
                harness.get_by_role_and_label(Role::Slider, name)
            } else {
                harness.get_by_label(name)
            };
            let from = control.rect().center();
            pointer_to(&mut harness, from);
            pointer_button(&mut harness, from, true);
            let shown = |harness: &Harness<'static, App>| {
                let node = if name == "VOLUME" {
                    harness.get_by_role_and_label(Role::Slider, name)
                } else {
                    harness.get_by_label(name)
                };
                node.accesskit_node().value().expect("it has a value")
            };
            let before = shown(&harness);
            let away = if name == "VOLUME" {
                egui::vec2(-37.0, 0.0)
            } else {
                egui::vec2(0.0, -20.0)
            };
            pointer_to(&mut harness, from + away);
            assert_ne!(shown(&harness), before, "{name}: dragged away");
            pointer_to(&mut harness, from);
            assert_eq!(shown(&harness), before, "{name}: dragged back");

            script.borrow_mut().projects.push_back(Some(target));
            // An answer the app must not need: the asked question fails the test below.
            script
                .borrow_mut()
                .save_changes
                .push_back(SaveChanges::Cancel);
            press(&mut harness, egui::Modifiers::COMMAND, key);

            let asked = script.borrow().save_changes_asked.clone();
            assert!(asked.is_empty(), "{name}, {key:?}: asked about {asked:?}");
        }
    }
}

#[test]
fn unsaved_changes_dont_save_then_a_cancelled_open_keeps_the_recovery_copy() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let recovery = folder.join(".recovery/project.json");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, &script, &folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    assert!(recovery.exists(), "the edit has a recovery copy");
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::DontSave);
        script.projects.push_back(None);
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::O);

    assert_eq!(harness.state().project().sources().len(), 2, "still edited");
    assert!(
        recovery.exists(),
        "the edits still open keep their recovery copy"
    );
}

#[test]
fn unsaved_changes_an_edit_undone_before_quitting_leaves_no_restore_to_offer() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, &script, &folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    set_clock(&mut harness, 1_120.0);
    assert!(
        folder.join(".recovery/project.json").exists(),
        "a recovery copy is left from the edit"
    );

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
    drop(harness);

    assert!(script.borrow().save_changes_asked.is_empty(), "no question");
    let reopened = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("A"), Vec::new(), &reopened);
    open(&mut harness, &reopened, &folder);
    assert!(
        reopened.borrow().restore_offers.is_empty(),
        "no restore is offered"
    );
    assert_eq!(harness.state().project(), &saved);
}

#[test]
fn unsaved_changes_quit_with_dont_save_leaves_no_recovery_copy_to_restore() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let saved = write_project(&folder, &[("break.wav", 4_410)]);
    let files = tempfile::tempdir().expect("a temporary folder");
    let wav = files.path().join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("Untitled"), vec![wav], &script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, &script, &folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    assert!(
        folder.join(".recovery/project.json").exists(),
        "the edit has a recovery copy"
    );
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
    // Frames after the answer, past the next recovery copy's time, write none.
    set_clock(&mut harness, 1_200.0);
    drop(harness);

    let reopened = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&device, &temp.path().join("A"), Vec::new(), &reopened);
    open(&mut harness, &reopened, &folder);
    assert!(
        reopened.borrow().restore_offers.is_empty(),
        "no restore is offered"
    );
    assert_eq!(harness.state().project(), &saved);
}

/// The app with its untitled Projects in `untitled` and the Project saved in `folder`
/// reopened from its recovery copy: opened, edited by importing `snare.wav` from
/// `files`, its recovery copy written, then opened again with Don't Save and the offer
/// to restore accepted. Returns the restored Project too.
fn reopen_from_recovery_copy(
    device: &SimulatedDevice,
    untitled: &Path,
    folder: &Path,
    files: &Path,
    script: &Rc<RefCell<Script>>,
) -> (Harness<'static, App>, Project) {
    write_project(folder, &[("break.wav", 4_410)]);
    let wav = files.join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let mut harness = start(device, untitled, vec![wav], script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, script, folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    let edited = harness.state().project().clone();
    assert!(
        folder.join(".recovery/project.json").exists(),
        "the edit has a recovery copy"
    );
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::DontSave);
        script.restore = true;
    }

    open(&mut harness, script, folder);

    assert_eq!(script.borrow().restore_offers, ["Beat"]);
    assert_eq!(harness.state().project(), &edited, "the edit is restored");
    (harness, edited)
}

#[test]
fn issue_115_reopening_the_open_project_from_its_recovery_copy_keeps_that_copy() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));

    let (_harness, restored) = reopen_from_recovery_copy(
        &device,
        &temp.path().join("Untitled"),
        &folder,
        files.path(),
        &script,
    );

    assert_eq!(
        Project::load_recovery(&folder).expect("a recovery copy"),
        restored,
        "the recovery copy holds the restored Project"
    );
}

#[test]
fn issue_115_after_an_unexpected_exit_the_restored_project_is_offered_again() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (crashed, restored) = reopen_from_recovery_copy(
        &device,
        &temp.path().join("Untitled"),
        &folder,
        files.path(),
        &script,
    );

    drop(crashed);

    let reopened = Rc::new(RefCell::new(Script {
        restore: true,
        ..Script::default()
    }));
    let mut harness = start(&device, &temp.path().join("A"), Vec::new(), &reopened);
    open(&mut harness, &reopened, &folder);
    assert_eq!(reopened.borrow().restore_offers, ["Beat"]);
    assert_eq!(
        harness.state().project(),
        &restored,
        "the same Project as the first restore"
    );
}

#[test]
fn issue_115_saving_the_restored_project_removes_its_recovery_copy() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, restored) = reopen_from_recovery_copy(
        &device,
        &temp.path().join("Untitled"),
        &folder,
        files.path(),
        &script,
    );

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);

    assert!(
        !folder.join(".recovery/project.json").exists(),
        "the recovery copy is removed"
    );
    assert_eq!(
        OpenProject::load(&folder)
            .expect("the saved Project")
            .project(),
        &restored,
        "project.json holds the restored Project"
    );
}

#[test]
fn issue_115_quitting_the_restored_project_with_dont_save_removes_its_recovery_copy() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let files = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = reopen_from_recovery_copy(
        &device,
        &temp.path().join("Untitled"),
        &folder,
        files.path(),
        &script,
    );
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
    // Frames after the answer, past the next recovery copy's time, write none.
    set_clock(&mut harness, 1_200.0);

    assert_eq!(script.borrow().save_changes_asked, ["Beat", "Beat"]);
    assert!(
        !folder.join(".recovery/project.json").exists(),
        "the recovery copy is removed"
    );
}

#[test]
fn unsaved_changes_dont_save_starts_the_new_project_without_saving() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(harness.state().project(), &Project::new());
    assert_eq!(script.borrow().save_dialogs, 0, "nothing is saved");
    assert!(
        untitled_folders(&untitled).is_empty(),
        "the untitled Project is deleted"
    );
}

#[test]
fn unsaved_changes_cancel_leaves_the_project_and_its_history_after_open() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let other = temp.path().join("Beat.s4mpler");
    write_project(&other, &[("break.wav", 4_410)]);
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);

    // No answer is prepared for the Open dialog: Cancel doesn't open it.
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::O);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(harness.state().project(), &edited, "the Project is kept");
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(
        harness.state().project(),
        &Project::new(),
        "the history is kept: undo takes the import back"
    );
}

#[test]
fn unsaved_changes_quit_with_save_saves_then_quits() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&device, &temp.path().join("Untitled"), temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script.save_locations.push_back(Some(target.clone()));
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert_eq!(script.borrow().save_dialogs, 1, "Save acts as Save As");
    assert!(harness.state().is_quitting());
    assert_eq!(
        OpenProject::load(&target)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
}

#[test]
fn unsaved_changes_the_close_button_with_dont_save_closes_without_saving() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    click_close_button(&mut harness);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert!(!close_cancelled(&harness));
    assert!(harness.state().is_quitting());
    assert_eq!(script.borrow().save_dialogs, 0, "nothing is saved");
    assert!(
        untitled_folders(&untitled).is_empty(),
        "the untitled Project is deleted"
    );
}

#[test]
fn untitled_save_as_deletes_the_untitled_folder() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    set_clock(&mut harness, 1_000.0);
    set_clock(&mut harness, 1_060.0);
    assert!(
        untitled_folder(&untitled)
            .join(".recovery/project.json")
            .exists(),
        "the untitled Project has a recovery copy"
    );
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));

    press(
        &mut harness,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::S,
    );

    assert!(target.join("project.json").exists(), "the Project is saved");
    assert!(
        target.join("sources/kick.wav").exists(),
        "its Source is copied"
    );
    assert!(
        untitled_folders(&untitled).is_empty(),
        "the untitled folder is deleted"
    );
}

/// Saves the Project as `target` with ⇧⌘S.
fn save_as(harness: &mut Harness<'_, App>, script: &Rc<RefCell<Script>>, target: &Path) {
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.to_owned()));
    press(
        harness,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::S,
    );
}

/// Asserts that the Project saved in `folder` opens as `project`, with every Source.
fn assert_opens_whole(folder: &Path, project: &Project) {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&SimulatedDevice::new(), temp.path(), Vec::new(), &script);
    open(&mut harness, &script, folder);
    assert_eq!(harness.state().project(), project);
    assert!(
        harness
            .query_by_label_contains("its Chops can't play.")
            .is_none(),
        "no Source is missing"
    );
}

#[test]
fn save_as_a_symlink_to_the_projects_own_folder_saves_in_place() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Kicks.s4mpler");
    let project = write_project(&folder, &[("break.wav", 4_410), ("hat.wav", 2_205)]);
    let link = temp.path().join("Link.s4mpler");
    std::os::unix::fs::symlink(&folder, &link).expect("the symlink is made");
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);
    open(&mut harness, &script, &folder);

    save_as(&mut harness, &script, &link);

    for (name, frames) in [("break.wav", 4_410), ("hat.wav", 2_205)] {
        let file = std::fs::read(folder.join("sources").join(name));
        assert!(
            file.expect("the Source is readable") == wav_bytes(frames, 1.0),
            "{name} is unchanged"
        );
    }
    assert_opens_whole(&folder, &project);
}

/// The app with the saved Project in `folder` open, its one unsaved edit, the import of
/// `snare.wav` from `files`, held in a recovery copy there.
fn start_with_recovery_copy(
    folder: &Path,
    files: &Path,
    untitled: &Path,
    script: &Rc<RefCell<Script>>,
) -> Harness<'static, App> {
    let wav = files.join("snare.wav");
    std::fs::write(&wav, wav_bytes(4_410, 0.5)).expect("the WAV is written");
    let mut harness = start(&SimulatedDevice::new(), untitled, vec![wav], script);
    set_clock(&mut harness, 1_000.0);
    open(&mut harness, script, folder);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    set_clock(&mut harness, 1_060.0);
    assert!(
        folder.join(".recovery/project.json").exists(),
        "the edit has a recovery copy"
    );
    harness
}

#[test]
fn save_as_from_a_saved_project_leaves_no_restore_to_offer_in_the_old_folder() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let old = temp.path().join("Beat.s4mpler");
    let saved = write_project(&old, &[("break.wav", 4_410)]);
    let target = temp.path().join("Beat 2.s4mpler");
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start_with_recovery_copy(&old, temp.path(), &untitled, &script);
    let edited = harness.state().project().clone();

    save_as(&mut harness, &script, &target);
    drop(harness);

    let reopened = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &reopened);
    open(&mut harness, &reopened, &old);
    assert!(
        reopened.borrow().restore_offers.is_empty(),
        "no restore is offered"
    );
    assert_eq!(harness.state().project(), &saved, "the old Project");
    assert_opens_whole(&target, &edited);
}

#[test]
fn save_as_succeeds_when_the_old_recovery_copy_cant_be_deleted() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let old = temp.path().join("Beat.s4mpler");
    write_project(&old, &[("break.wav", 4_410)]);
    let target = temp.path().join("Beat 2.s4mpler");
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start_with_recovery_copy(&old, temp.path(), &untitled, &script);
    let edited = harness.state().project().clone();
    let recovery = old.join(".recovery");
    let allow = |mode| {
        std::fs::set_permissions(&recovery, std::fs::Permissions::from_mode(mode))
            .expect("the permissions are set");
    };
    allow(0o500);

    save_as(&mut harness, &script, &target);
    // So that the temporary folder can be deleted.
    allow(0o700);

    assert!(
        recovery.join("project.json").exists(),
        "the recovery copy couldn't be deleted"
    );
    assert!(
        harness.query_by_label_contains("can't be saved").is_none(),
        "no failure is shown"
    );
    assert_opens_whole(&target, &edited);
    // The app works in the new folder, with nothing left to save: Quit doesn't ask.
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
    assert!(harness.state().is_quitting());
    assert!(script.borrow().save_changes_asked.is_empty());
}

#[test]
fn untitled_save_as_a_symlink_to_its_own_folder_saves_in_place() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&SimulatedDevice::new(), &untitled, temp.path(), &script);
    let folder = untitled_folder(&untitled);
    let link = temp.path().join("Link.s4mpler");
    std::os::unix::fs::symlink(&folder, &link).expect("the symlink is made");

    save_as(&mut harness, &script, &link);

    assert_opens_whole(&folder, &edited);
}

/// Every file under `folder` with its bytes, and every folder, by path.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(folder).expect("the folder is readable") {
        let path = entry.expect("the folder is readable").path();
        if path.is_dir() {
            found.extend(contents(&path));
            found.insert(path, None);
        } else {
            let bytes = std::fs::read(&path).expect("the file is readable");
            found.insert(path, Some(bytes));
        }
    }
    found
}

#[test]
fn save_as_inside_the_open_untitled_projects_folder_is_refused() {
    for through_symlink in [false, true] {
        let temp = tempfile::tempdir().expect("a temporary folder");
        let untitled = temp.path().join("Untitled");
        let script = Rc::new(RefCell::new(Script::default()));
        let (mut harness, edited) =
            start_with_unsaved_import(&SimulatedDevice::new(), &untitled, temp.path(), &script);
        let folder = untitled_folder(&untitled);
        let mut parent = folder.join("sources");
        if through_symlink {
            let link = temp.path().join("Link");
            std::os::unix::fs::symlink(&parent, &link).expect("the symlink is made");
            parent = link;
        }
        let before = contents(&untitled);
        support::show_play_view(&mut harness);

        save_as(&mut harness, &script, &parent.join("Kicks.s4mpler"));

        let name = folder.file_name().expect("a name").to_string_lossy();
        assert!(
            label_exists(
                &harness,
                &format!(
                    "Kicks.s4mpler can't be saved: it would be inside {name}, \
                     the folder of an untitled Project."
                )
            ),
            "the message names the folder, from the Play View too"
        );
        assert!(contents(&untitled) == before, "nothing written or deleted");
        assert_eq!(harness.state().project(), &edited, "still open");
        script
            .borrow_mut()
            .save_changes
            .push_back(SaveChanges::Cancel);
        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);
        assert_eq!(
            script.borrow().save_changes_asked,
            ["Untitled"],
            "still an untitled Project with unsaved changes"
        );
    }
}

#[test]
fn save_as_inside_another_untitled_projects_folder_is_refused() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let other = temp.path().join("Beat.s4mpler");
    write_project(&other, &[("break.wav", 4_410)]);
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);
    open(&mut harness, &script, &other);
    // Another running app's, made after this one started.
    let folder = untitled.join("Untitled 1.s4mpler");
    write_crashed_project(&folder, "old.wav", Duration::ZERO);
    let before = contents(temp.path());

    save_as(&mut harness, &script, &folder.join("Kicks.s4mpler"));

    assert!(label_exists(
        &harness,
        "Kicks.s4mpler can't be saved: it would be inside Untitled 1.s4mpler, \
         the folder of an untitled Project."
    ));
    assert!(
        contents(temp.path()) == before,
        "nothing written or deleted"
    );
}

#[test]
fn save_as_onto_another_untitled_projects_folder_is_refused() {
    for through_symlink in [false, true] {
        let temp = tempfile::tempdir().expect("a temporary folder");
        let untitled = temp.path().join("Untitled");
        let script = Rc::new(RefCell::new(Script::default()));
        let (mut harness, edited) =
            start_with_unsaved_import(&SimulatedDevice::new(), &untitled, temp.path(), &script);
        // Another running app's, made after this one started.
        let folder = untitled.join("Untitled 1.s4mpler");
        write_crashed_project(&folder, "kick.wav", Duration::ZERO);
        let mut target = folder;
        if through_symlink {
            let link = temp.path().join("Link.s4mpler");
            std::os::unix::fs::symlink(&target, &link).expect("the symlink is made");
            target = link;
        }
        let before = contents(&untitled);

        save_as(&mut harness, &script, &target);

        let name = target.file_name().expect("a name").to_string_lossy();
        let message = format!(
            "{name} can't be saved: Untitled 1.s4mpler is the folder of another untitled Project."
        );
        assert!(label_exists(&harness, &message), "{message}");
        assert!(contents(&untitled) == before, "nothing written or deleted");
        assert_eq!(harness.state().project(), &edited, "still open");
    }
}

#[test]
fn save_as_into_the_old_projects_recovery_folder_is_refused() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let old = temp.path().join("Beat.s4mpler");
    write_project(&old, &[("break.wav", 4_410)]);
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start_with_recovery_copy(&old, temp.path(), &untitled, &script);
    let edited = harness.state().project().clone();
    let recovery = old.join(".recovery");
    let link = temp.path().join("Link.s4mpler");
    std::os::unix::fs::symlink(&recovery, &link).expect("the symlink is made");
    let before = contents(&old);

    for target in [
        recovery.join("Beat 2.s4mpler"),
        recovery.join("Takes/Beat 3.s4mpler"),
        link.join("Beat 4.s4mpler"),
        link,
    ] {
        support::show_play_view(&mut harness);

        save_as(&mut harness, &script, &target);

        let name = target.file_name().expect("a name").to_string_lossy();
        let message = format!(
            "{name} can't be saved: it would be inside .recovery, \
             the folder of Beat.s4mpler's recovery copy."
        );
        assert!(label_exists(&harness, &message), "{message}");
        assert!(contents(&old) == before, "nothing written or deleted");
        assert_eq!(harness.state().project(), &edited, "still open");
    }
}

#[test]
fn save_as_into_a_recovery_folder_not_made_yet_is_refused() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let old = temp.path().join("Beat.s4mpler");
    write_project(&old, &[("break.wav", 4_410)]);
    let script = Rc::new(RefCell::new(Script::default()));
    let untitled = temp.path().join("Untitled");
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);
    open(&mut harness, &script, &old);
    let before = contents(&old);

    // The Mac's disk ignores case: this is the same folder.
    for folder in [".recovery", ".Recovery"] {
        save_as(
            &mut harness,
            &script,
            &old.join(folder).join("Beat 2.s4mpler"),
        );

        assert!(contents(&old) == before, "{folder}: nothing written");
    }
}

#[test]
fn save_as_beside_the_untitled_projects_is_allowed() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) =
        start_with_unsaved_import(&SimulatedDevice::new(), &untitled, temp.path(), &script);
    let target = untitled.join("Kicks.s4mpler");

    save_as(&mut harness, &script, &target);
    // Onto the saved Project, from another one.
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    save_as(&mut harness, &script, &target);

    assert_opens_whole(&target, &edited);
}

#[test]
fn untitled_folder_opened_through_a_symlink_is_kept() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = restoring(true);
    let (mut harness, edited) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    set_clock(&mut harness, 1_000.0);
    set_clock(&mut harness, 1_060.0);
    let link = temp.path().join("Link.s4mpler");
    std::os::unix::fs::symlink(untitled_folder(&untitled), &link).expect("the symlink is made");
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);

    open(&mut harness, &script, &link);

    assert_eq!(script.borrow().restore_offers, ["Link"]);
    assert_eq!(harness.state().project(), &edited, "the restored Project");
    assert!(
        link.join("sources/kick.wav").exists(),
        "its Source is still in the folder"
    );
}

#[test]
fn untitled_save_as_keeps_the_source_of_an_undone_import_for_redo() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);

    save_as(&mut harness, &script, &target);
    press(
        &mut harness,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);

    assert_eq!(harness.state().project(), &edited, "the import is redone");
    assert_opens_whole(&target, &edited);
}

#[test]
fn unsaved_changes_a_save_that_fails_cancels_the_action_and_keeps_everything() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    // A Project folder can't be made inside a file.
    let blocker = temp.path().join("not a folder");
    std::fs::write(&blocker, b"").expect("the file is written");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    set_clock(&mut harness, 1_000.0);
    set_clock(&mut harness, 1_060.0);
    let recovery = untitled_folder(&untitled).join(".recovery/project.json");
    let recovery_before = std::fs::read(&recovery).expect("a recovery copy");
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::Save);
        script
            .save_locations
            .push_back(Some(blocker.join("Kicks.s4mpler")));
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);

    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert!(
        harness
            .query_by_label_contains("Kicks.s4mpler can't be saved: ")
            .is_some(),
        "the message names the Project that can't be saved"
    );
    assert_eq!(harness.state().project(), &edited, "New is cancelled");
    assert_eq!(
        std::fs::read(&recovery).expect("the recovery copy"),
        recovery_before,
        "the recovery copy is unchanged"
    );
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(
        harness.state().project(),
        &Project::new(),
        "the history is kept: undo takes the import back"
    );
}

/// Writes what a crash leaves of an untitled Project into `folder`: the Project of
/// [`write_project`] with the Source `source`, only in a recovery copy written `age`
/// ago. Returns the Project.
fn write_crashed_project(folder: &Path, source: &str, age: Duration) -> Project {
    let project = write_project(folder, &[(source, 4_410)]);
    std::fs::remove_file(folder.join("project.json")).expect("project.json is removed");
    project
        .save_recovery(folder)
        .expect("the recovery copy is written");
    date_recovery_copy(folder, SystemTime::now() - age);
    project
}

/// Makes the recovery copy in `folder` one last written at `time`.
fn date_recovery_copy(folder: &Path, time: SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(folder.join(".recovery/project.json"))
        .and_then(|copy| copy.set_modified(time))
        .expect("the recovery copy is dated");
}

/// The time that macOS's `date` gives for `arguments`, which are in local time.
fn local_time(arguments: &[&str]) -> SystemTime {
    let output = std::process::Command::new("/bin/date")
        .arg("-j")
        .args(arguments)
        .arg("+%s")
        .output()
        .expect("date runs");
    let seconds = String::from_utf8(output.stdout).expect("date prints text");
    let seconds = seconds.trim().parse().expect("date prints seconds");
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// 7:53 AM today, local time.
fn today_7_53_am() -> SystemTime {
    local_time(&["-v7H", "-v53M"])
}

/// 4:05 PM on March 4, 2025, local time.
fn march_4_2025_4_05_pm() -> SystemTime {
    local_time(&["-f", "%Y-%m-%d %H:%M:%S", "2025-03-04 16:05:00"])
}

/// Longer ago than [`march_4_2025_4_05_pm`].
const YEARS: Duration = Duration::from_secs(20 * 365 * 24 * 60 * 60);

/// A script whose offers to restore a recovery copy are answered with `restore`.
fn restoring(restore: bool) -> Rc<RefCell<Script>> {
    Rc::new(RefCell::new(Script {
        restore,
        ..Script::default()
    }))
}

/// Asserts that an app launched now offers nothing to restore from `untitled`.
fn assert_next_launch_offers_nothing(untitled: &Path) {
    let script = restoring(false);
    let harness = start(&SimulatedDevice::new(), untitled, Vec::new(), &script);
    assert!(script.borrow().restore_offers.is_empty(), "nothing offered");
    assert_eq!(harness.state().project(), &Project::new());
}

#[test]
fn untitled_project_of_a_crashed_app_is_restored_on_launch_and_saving_asks_where() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let target = temp.path().join("Kicks.s4mpler");
    let device = SimulatedDevice::new();
    let crashed_script = Rc::new(RefCell::new(Script::default()));
    let (mut crashed, edited) =
        start_with_unsaved_import(&device, &untitled, temp.path(), &crashed_script);
    set_clock(&mut crashed, 1_000.0);
    set_clock(&mut crashed, 1_060.0);
    // Dropped without Quit, as a crash ends it.
    drop(crashed);

    let script = restoring(true);
    let mut harness = start(&device, &untitled, Vec::new(), &script);

    assert_eq!(script.borrow().restore_offers, ["Untitled"]);
    assert_eq!(harness.state().project(), &edited);
    assert!(
        label_exists(&harness, "kick.wav, 0:00 · 44.1 kHz · mono · 0 Chops"),
        "the Source is read back"
    );
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);
    assert_eq!(script.borrow().save_dialogs, 1, "Save asks where");
    assert_eq!(
        OpenProject::load(&target)
            .expect("the saved Project loads")
            .project(),
        &edited
    );
    assert!(target.join("sources/kick.wav").exists());
    drop(harness);
    assert_next_launch_offers_nothing(&untitled);
}

#[test]
fn untitled_restore_brings_back_chops_and_pad_settings_as_unsaved_changes() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let folder = untitled.join("Untitled 1.s4mpler");
    let left = write_crashed_project(&folder, "break.wav", Duration::ZERO);
    let script = restoring(true);
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);

    assert_eq!(harness.state().project(), &left);
    assert!(label_exists(
        &harness,
        "break.wav, 0:00 · 44.1 kHz · mono · 1 Chop"
    ));
    assert!(
        folder.join(".recovery/project.json").exists(),
        "another crash would leave it to restore again"
    );
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::DontSave);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);
    assert_eq!(script.borrow().save_changes_asked, ["Untitled"]);
    assert!(!folder.exists(), "Don't Save deletes the restored Project");
}

#[test]
fn untitled_discard_deletes_the_newest_and_the_next_launch_offers_the_older_one() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    // Named against their age: the recovery copy's date tells which is the newest.
    let older = untitled.join("Untitled 2.s4mpler");
    let newest = untitled.join("Untitled 1.s4mpler");
    let older_project = write_crashed_project(&older, "old.wav", Duration::from_secs(60));
    write_crashed_project(&newest, "new.wav", Duration::ZERO);
    let device = SimulatedDevice::new();

    let discard = restoring(false);
    let harness = start(&device, &untitled, Vec::new(), &discard);

    assert_eq!(discard.borrow().restore_offers, ["Untitled"], "one offer");
    assert_eq!(harness.state().project(), &Project::new());
    assert!(!newest.exists(), "the discarded Project is deleted");
    assert!(older.exists(), "the older one is kept");
    drop(harness);

    let restore = restoring(true);
    let harness = start(&device, &untitled, Vec::new(), &restore);
    assert_eq!(restore.borrow().restore_offers, ["Untitled"]);
    assert_eq!(harness.state().project(), &older_project);
}

/// New, Open and Quit after Don't Save delete the whole untitled folder, its recovery
/// copy and its Sources, and nothing is written there afterwards.
#[test]
fn untitled_folder_is_deleted_by_new_open_and_quit_after_dont_save() {
    for key in [egui::Key::N, egui::Key::O, egui::Key::Q] {
        let temp = tempfile::tempdir().expect("a temporary folder");
        let untitled = temp.path().join("Untitled");
        let other = temp.path().join("Beat.s4mpler");
        write_project(&other, &[("break.wav", 4_410)]);
        let device = SimulatedDevice::new();
        let script = Rc::new(RefCell::new(Script::default()));
        let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
        set_clock(&mut harness, 1_000.0);
        set_clock(&mut harness, 1_060.0);
        let folder = untitled_folder(&untitled);
        assert!(folder.join(".recovery/project.json").exists(), "{key:?}");
        assert!(folder.join("sources/kick.wav").exists(), "{key:?}");
        {
            let mut script = script.borrow_mut();
            script.save_changes.push_back(SaveChanges::DontSave);
            script.projects.push_back(Some(other));
        }

        press(&mut harness, egui::Modifiers::COMMAND, key);
        set_clock(&mut harness, 1_200.0);

        assert!(untitled_folders(&untitled).is_empty(), "{key:?}");
        drop(harness);
        assert_next_launch_offers_nothing(&untitled);
    }
}

#[test]
fn untitled_folder_is_deleted_on_quit_when_its_edits_were_undone() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);
    assert!(
        untitled_folder(&untitled).join("sources/kick.wav").exists(),
        "the undone import left its copy"
    );

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert!(script.borrow().save_changes_asked.is_empty(), "no question");
    assert!(untitled_folders(&untitled).is_empty());
}

#[test]
fn untitled_project_never_edited_leaves_no_folder_on_quit() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let script = Rc::new(RefCell::new(Script::default()));
    let mut harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);
    set_clock(&mut harness, 1_000.0);
    set_clock(&mut harness, 1_060.0);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);

    assert!(harness.state().is_quitting());
    assert!(untitled_folders(&untitled).is_empty());
}

#[test]
fn untitled_folder_is_kept_when_open_is_cancelled_after_dont_save() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (mut harness, edited) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);
    {
        let mut script = script.borrow_mut();
        script.save_changes.push_back(SaveChanges::DontSave);
        script.projects.push_back(None);
    }

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::O);

    assert_eq!(harness.state().project(), &edited, "still open");
    assert!(untitled_folder(&untitled).join("sources/kick.wav").exists());
}

#[test]
fn untitled_folders_without_a_recovery_copy_are_deleted_on_launch() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let crashed_script = Rc::new(RefCell::new(Script::default()));
    let (crashed, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &crashed_script);
    drop(crashed);
    assert_eq!(untitled_folders(&untitled).len(), 1, "left by the crash");

    assert_next_launch_offers_nothing(&untitled);

    assert!(untitled_folders(&untitled).is_empty());
}

/// Versions that didn't refuse a Save As there left such Projects.
#[test]
fn untitled_folder_deleted_on_launch_keeps_a_project_saved_inside_it() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let folder = untitled.join("Untitled 1.s4mpler");
    let saved = folder.join("Kicks.s4mpler");
    write_crashed_project(&folder, "old.wav", Duration::ZERO);
    std::fs::remove_dir_all(folder.join(".recovery")).expect("the recovery copy is removed");
    let project = write_project(&saved, &[("kick.wav", 4_410)]);

    assert_next_launch_offers_nothing(&untitled);

    assert!(
        !folder.join("sources").exists(),
        "the untitled Project is deleted"
    );
    assert_opens_whole(&saved, &project);
}

#[test]
fn untitled_project_open_in_another_running_app_is_neither_offered_nor_deleted() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let device = SimulatedDevice::new();
    let script = Rc::new(RefCell::new(Script::default()));
    let (_running, _) = start_with_unsaved_import(&device, &untitled, temp.path(), &script);

    assert_next_launch_offers_nothing(&untitled);

    assert!(untitled_folder(&untitled).join("sources/kick.wav").exists());
}

/// Writes an untitled Project into `untitled` that a crash left `age` ago, with `json` as
/// its recovery copy. Returns its folder.
fn write_unreadable_project(untitled: &Path, name: &str, age: Duration, json: &str) -> PathBuf {
    let folder = untitled.join(name);
    write_crashed_project(&folder, "break.wav", age);
    let copy = folder.join(".recovery/project.json");
    std::fs::write(&copy, json).expect("the recovery copy is replaced");
    date_recovery_copy(&folder, SystemTime::now() - age);
    folder
}

#[test]
fn untitled_recovery_copy_that_is_damaged_goes_to_the_trash_and_the_next_is_offered() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let trash = temp.path().join("Trash");
    let newest = write_unreadable_project(&untitled, "Untitled 4.s4mpler", Duration::ZERO, "{");
    date_recovery_copy(&newest, today_7_53_am());
    let second = write_unreadable_project(&untitled, "Untitled 3.s4mpler", Duration::ZERO, "");
    date_recovery_copy(&second, march_4_2025_4_05_pm());
    let third = untitled.join("Untitled 1.s4mpler");
    let project = write_crashed_project(&third, "old.wav", YEARS);
    let oldest = untitled.join("Untitled 2.s4mpler");
    write_crashed_project(&oldest, "older.wav", 2 * YEARS);
    let left = [contents(&newest).len(), contents(&second).len()];
    let script = restoring(true);
    script.borrow_mut().trash = Some(trash.clone());

    let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);

    for name in [
        "Untitled (last edited today 7:53 AM)",
        "Untitled (last edited Mar 4, 2025 4:05 PM)",
    ] {
        let message = format!(
            "{name} can't be restored: its project.json is damaged. \
             Its folder was moved to the Trash."
        );
        assert!(label_exists(&harness, &message), "{message}");
    }
    assert!(!newest.exists() && !second.exists(), "both are moved");
    assert_eq!(
        [
            contents(&trash.join("Untitled 4.s4mpler")).len(),
            contents(&trash.join("Untitled 3.s4mpler")).len()
        ],
        left,
        "nothing in them is deleted"
    );
    assert_eq!(script.borrow().restore_offers, ["Untitled"], "one offer");
    assert_eq!(harness.state().project(), &project, "the next newest one");
    assert!(oldest.exists(), "the oldest one waits for the next launch");
}

#[test]
fn untitled_projects_kept_in_one_launch_are_told_apart_by_when_they_were_last_edited() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let blocked = untitled.join("Untitled 3.s4mpler");
    write_crashed_project(&blocked, "new.wav", Duration::ZERO);
    let json = r#"{"schema_version": 999, "patterns": []}"#;
    let newer = write_unreadable_project(&untitled, "Untitled 2.s4mpler", Duration::ZERO, json);
    date_recovery_copy(&newer, today_7_53_am());
    let damaged = write_unreadable_project(&untitled, "Untitled 1.s4mpler", Duration::ZERO, "{");
    date_recovery_copy(&damaged, march_4_2025_4_05_pm());
    let allow = |mode| {
        std::fs::set_permissions(
            blocked.join(".recovery"),
            std::fs::Permissions::from_mode(mode),
        )
        .expect("the permissions are set");
    };
    // Hides when the recovery copy was written, too.
    allow(0o000);
    // With no Trash, every folder is kept.
    let script = restoring(true);

    let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);
    // So that the temporary folder can be deleted.
    allow(0o700);

    assert!(
        harness
            .query_by_label_contains("Untitled can't be restored: it can't be read")
            .is_some(),
        "no time that isn't known"
    );
    for message in [
        "Untitled (last edited today 7:53 AM) can't be restored: \
         a newer version of s4mpler wrote it. Its folder was kept.",
        "Untitled (last edited Mar 4, 2025 4:05 PM) can't be restored: \
         its project.json is damaged. Its folder was kept: it can't be moved to the Trash \
         (“Untitled” can’t be moved because “Untitled” is locked).",
    ] {
        assert!(label_exists(&harness, message), "{message}");
    }
    assert!(blocked.exists() && newer.exists() && damaged.exists());
}

#[test]
fn untitled_recovery_copy_that_may_not_be_read_goes_to_the_trash_and_the_next_is_offered() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let trash = temp.path().join("Trash");
    let blocked = untitled.join("Untitled 2.s4mpler");
    write_crashed_project(&blocked, "new.wav", Duration::ZERO);
    let older = untitled.join("Untitled 1.s4mpler");
    let project = write_crashed_project(&older, "old.wav", Duration::from_secs(60));
    let allow = |folder: &Path, mode| {
        std::fs::set_permissions(
            folder.join(".recovery"),
            std::fs::Permissions::from_mode(mode),
        )
        .expect("the permissions are set");
    };
    allow(&blocked, 0o000);
    let script = restoring(true);
    script.borrow_mut().trash = Some(trash.clone());

    let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);

    assert!(
        harness
            .query_by_label_contains("Untitled can't be restored: it can't be read")
            .is_some()
    );
    let trashed = trash.join("Untitled 2.s4mpler");
    assert!(!blocked.exists() && trashed.join("sources/new.wav").exists());
    assert_eq!(harness.state().project(), &project);
    // So that the temporary folder can be deleted.
    allow(&trashed, 0o700);
}

#[test]
fn untitled_project_that_cant_go_to_the_trash_is_kept_and_the_next_is_offered() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let damaged = write_unreadable_project(&untitled, "Untitled 2.s4mpler", Duration::ZERO, "{");
    let older = untitled.join("Untitled 1.s4mpler");
    let project = write_crashed_project(&older, "old.wav", Duration::from_secs(60));
    let before = contents(&damaged);
    let script = restoring(true);

    let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);

    assert!(label_exists(
        &harness,
        "Untitled can't be restored: its project.json is damaged. \
         Its folder was kept: it can't be moved to the Trash \
         (“Untitled” can’t be moved because “Untitled” is locked)."
    ));
    assert!(contents(&damaged) == before, "the folder is unchanged");
    assert_eq!(script.borrow().restore_offers, ["Untitled"]);
    assert_eq!(harness.state().project(), &project);
}

#[test]
fn untitled_recovery_copy_of_a_newer_version_is_kept_and_the_next_is_offered() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let json = r#"{"schema_version": 999, "patterns": []}"#;
    let newer = write_unreadable_project(&untitled, "Untitled 2.s4mpler", Duration::ZERO, json);
    let older = untitled.join("Untitled 1.s4mpler");
    write_crashed_project(&older, "old.wav", Duration::from_secs(60));
    let before = contents(&newer);
    // Discarded: the message stays when no Project is restored after it.
    let script = restoring(false);
    script.borrow_mut().trash = Some(temp.path().join("Trash"));

    let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &script);

    assert!(label_exists(
        &harness,
        "Untitled can't be restored: a newer version of s4mpler wrote it. \
         Its folder was kept."
    ));
    assert!(contents(&newer) == before, "the folder is unchanged");
    assert!(!temp.path().join("Trash").exists(), "nothing in the Trash");
    assert_eq!(script.borrow().restore_offers, ["Untitled"]);
    assert_eq!(harness.state().project(), &Project::new());
    assert!(!older.exists(), "the offered one was discarded");
}

/// eframe shows the window once its first frame is painted.
#[test]
fn untitled_restore_is_offered_after_the_first_frame() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    write_crashed_project(
        &untitled.join("Untitled 1.s4mpler"),
        "old.wav",
        Duration::ZERO,
    );
    let frames_before_offer = Rc::new(RefCell::new(Vec::new()));
    let offers = Rc::clone(&frames_before_offer);
    let script = restoring(true);
    let dialogs = dialogs(&script);

    let _harness = start_app_with_dialogs(
        &SimulatedDevice::new(),
        &untitled,
        Vec::new(),
        move |ctx| {
            let ctx = ctx.clone();
            ProjectDialogs {
                offer_restore: Box::new(move |_| {
                    offers.borrow_mut().push(ctx.cumulative_frame_nr());
                    true
                }),
                ..dialogs
            }
        },
        move_to_trash(&script),
    );

    assert_eq!(*frames_before_offer.borrow(), [1]);
}

/// Drops its files on the window with the first frame, before the window shows: a
/// command that comes in before the app offers to restore an untitled Project.
struct DroppedOnLaunch(Vec<PathBuf>);

impl egui::Plugin for DroppedOnLaunch {
    fn debug_name(&self) -> &'static str {
        "dropped on launch"
    }

    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        input.dropped_files.extend(
            self.0
                .drain(..)
                .map(|file| Arc::new(Dropped(file)) as egui::DroppedFileHandle),
        );
    }
}

/// Launches the app with an untitled Project that a crash left in `untitled`, and a WAV
/// from `files` dropped on its window with the first frame: the import is an unsaved
/// change when the app comes to offer the restore. The script answers the question about
/// it with Cancel. Returns the Project that the crash left, and its folder.
fn launch_with_the_restore_cancelled(
    untitled: &Path,
    files: &Path,
    script: &Rc<RefCell<Script>>,
) -> (Harness<'static, App>, Project, PathBuf) {
    let folder = untitled.join("Untitled 1.s4mpler");
    let crashed = write_crashed_project(&folder, "break.wav", Duration::ZERO);
    let wav = files.join("kick.wav");
    std::fs::write(&wav, wav_bytes(4_410, 1.0)).expect("the WAV is written");
    script
        .borrow_mut()
        .save_changes
        .push_back(SaveChanges::Cancel);
    let (dialogs, trash) = (dialogs(script), move_to_trash(script));
    let harness = start_app_with_dialogs(
        &SimulatedDevice::new(),
        untitled,
        Vec::new(),
        move |ctx| {
            ctx.add_plugin(DroppedOnLaunch(vec![wav]));
            dialogs
        },
        trash,
    );
    assert_eq!(
        script.borrow().save_changes_asked,
        ["Untitled"],
        "the app asks about the import before the offer"
    );
    assert_eq!(
        harness.state().project().sources().len(),
        1,
        "Cancel keeps the import"
    );
    assert!(
        script.borrow().restore_offers.is_empty(),
        "no offer while the import is unsaved"
    );
    (harness, crashed, folder)
}

#[test]
fn untitled_restore_cancelled_by_the_question_before_it_is_kept_until_the_changes_are_undone() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let script = restoring(true);
    let (mut harness, crashed, _) =
        launch_with_the_restore_cancelled(&untitled, temp.path(), &script);

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Z);

    assert_eq!(script.borrow().restore_offers, ["Untitled"]);
    assert_eq!(harness.state().project(), &crashed, "the offer restores it");
    set_clock(&mut harness, 1_000.0);
    assert_eq!(script.borrow().restore_offers, ["Untitled"], "offered once");
}

#[test]
fn untitled_restore_waiting_doesnt_ask_again_about_the_unsaved_changes() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let script = restoring(true);
    let (mut harness, _, folder) =
        launch_with_the_restore_cancelled(&untitled, temp.path(), &script);

    // Minutes of frames, a recovery copy of the import among them.
    set_clock(&mut harness, 1_000.0);
    set_clock(&mut harness, 1_060.0);
    set_clock(&mut harness, 1_200.0);

    assert_eq!(
        script.borrow().save_changes_asked,
        ["Untitled"],
        "asked once"
    );
    assert!(script.borrow().restore_offers.is_empty(), "no offer yet");
    assert_eq!(harness.state().project().sources().len(), 1);
    assert!(
        folder.join(".recovery/project.json").exists(),
        "the offered Project is kept"
    );
}

#[test]
fn untitled_restore_waiting_is_offered_once_the_project_is_saved() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let untitled = temp.path().join("Untitled");
    let target = temp.path().join("Kicks.s4mpler");
    let script = restoring(false);
    let (mut harness, _, folder) =
        launch_with_the_restore_cancelled(&untitled, temp.path(), &script);
    script
        .borrow_mut()
        .save_locations
        .push_back(Some(target.clone()));

    press(&mut harness, egui::Modifiers::COMMAND, egui::Key::S);

    assert_eq!(script.borrow().restore_offers, ["Untitled"]);
    assert!(!folder.exists(), "the declined Project is deleted");
    let saved = OpenProject::load(&target).expect("the saved Project loads");
    assert_eq!(
        harness.state().project(),
        saved.project(),
        "the saved one stays"
    );
    set_clock(&mut harness, 1_000.0);
    assert_eq!(script.borrow().restore_offers, ["Untitled"], "offered once");
}

#[test]
fn untitled_restore_waiting_is_left_for_the_next_launch_when_the_app_quits() {
    for answer in [SaveChanges::Save, SaveChanges::DontSave] {
        let temp = tempfile::tempdir().expect("a temporary folder");
        let untitled = temp.path().join("Untitled");
        let script = restoring(true);
        let (mut harness, crashed, folder) =
            launch_with_the_restore_cancelled(&untitled, temp.path(), &script);
        {
            let mut script = script.borrow_mut();
            script.save_changes.push_back(answer);
            script
                .save_locations
                .push_back(Some(temp.path().join("Kicks.s4mpler")));
        }

        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
        set_clock(&mut harness, 1_000.0);

        assert!(harness.state().is_quitting(), "{answer:?}");
        assert!(script.borrow().restore_offers.is_empty(), "{answer:?}");
        assert!(
            folder.join(".recovery/project.json").exists(),
            "{answer:?}: the offered Project and its recovery copy stay"
        );
        drop(harness);

        let next = restoring(true);
        let harness = start(&SimulatedDevice::new(), &untitled, Vec::new(), &next);
        assert_eq!(next.borrow().restore_offers, ["Untitled"], "{answer:?}");
        assert_eq!(harness.state().project(), &crashed, "{answer:?}");
    }
}
