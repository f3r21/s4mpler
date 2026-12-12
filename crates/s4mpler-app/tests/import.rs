//! Seam 4 of ADR-0010: importing Sources into the app on a simulated audio device.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_project::{Channels, SourceFrames};
use support::{
    SimulatedDevice, start_app_in, start_app_in_drawing_missing_glyphs, untitled_folder,
    untitled_folders,
};

/// A file dropped on the window, as eframe hands it to egui.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|err| err.to_string())
    }
}

/// Writes a 16-bit WAV file of `frames` frames of `channels` channels at `sample_rate`,
/// holding a 441 Hz sine on every channel, into `folder`.
fn write_wav(folder: &Path, name: &str, sample_rate: u32, channels: u16, frames: u32) -> PathBuf {
    let path = folder.join(name);
    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("the test WAV is written");
    for frame in 0..frames {
        let phase = std::f32::consts::TAU * 441.0 * frame as f32 / sample_rate as f32;
        let sample = (phase.sin() * 16_000.0) as i16;
        for _ in 0..channels {
            writer
                .write_sample(sample)
                .expect("the test WAV is written");
        }
    }
    writer.finalize().expect("the test WAV is written");
    path
}

/// Drops `files` on the app's window and lets it handle them.
fn drop_files(harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>, files: &[PathBuf]) {
    harness.input_mut().dropped_files.extend(
        files
            .iter()
            .map(|file| Arc::new(Dropped(file.clone())) as egui::DroppedFileHandle),
    );
    harness.run();
}

/// Whether the SourceItem `node` is marked as the shown Source; egui reports a
/// widget's selected state as toggled.
fn is_shown(node: &egui_kittest::Node<'_>) -> bool {
    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

/// The files in the `sources/` folder of the untitled Project kept in `untitled`, sorted.
fn copied_sources(untitled: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(untitled_folder(untitled).join("sources"))
        .expect("the sources folder is readable");
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("sources/ is readable").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn m1_ac_01_a_dropped_wav_becomes_a_source_copied_into_the_project() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let project = project.path().join("Untitled");
    // 1.5 s of mono at 44.1 kHz.
    let wav = write_wav(files.path(), "Tone take 1.wav", 44_100, 1, 66_150);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, &project, Vec::new());

    drop_files(&mut harness, std::slice::from_ref(&wav));

    let item = harness.get_by_label("Tone take 1.wav, 0:01 · 44.1 kHz · mono · 0 Chops");
    assert!(is_shown(&item), "the new Source is shown");
    let sources = harness.state().project().sources();
    assert_eq!(sources.len(), 1, "one Source in the Project");
    assert_eq!(sources[0].file_name, "Tone take 1.wav");
    assert_eq!(sources[0].sample_rate, 44_100);
    assert_eq!(sources[0].channels, Channels::Mono);
    assert_eq!(sources[0].length, SourceFrames(66_150));
    assert_eq!(copied_sources(&project), ["Tone take 1.wav"]);
    assert_eq!(
        std::fs::read(untitled_folder(&project).join("sources/Tone take 1.wav"))
            .expect("the copy is readable"),
        std::fs::read(&wav).expect("the original is readable"),
        "the copy has the original's bytes"
    );
}

#[test]
fn m1_ac_01_several_sources_are_listed_and_a_click_shows_one() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let first = write_wav(files.path(), "kick.wav", 48_000, 2, 24_000);
    let second = write_wav(files.path(), "loop.wav", 22_050, 2, 22_050 * 75);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());

    drop_files(&mut harness, &[first, second]);

    let kick = "kick.wav, 0:00 · 48 kHz · stereo · 0 Chops";
    let looped = "loop.wav, 1:15 · 22.05 kHz · stereo · 0 Chops";
    assert!(!is_shown(&harness.get_by_label(kick)));
    assert!(is_shown(&harness.get_by_label(looped)));
    harness.get_by_label(kick).click();
    harness.run();
    assert!(is_shown(&harness.get_by_label(kick)));
    assert!(!is_shown(&harness.get_by_label(looped)));
}

/// A file of `tests/media/`, written by its `generate.sh`.
fn media(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

#[test]
fn m1_ac_01_aiff_flac_mp3_aac_and_alac_files_become_sources() {
    // Each file holds 0.5 s of a sine (tests/media/generate.sh). Lossless files keep
    // exactly that many frames; lossy encoders add up to a few thousand frames of delay
    // and padding.
    let files = [
        ("tone.aiff", 44_100, Channels::Mono, 22_050..=22_050),
        ("tone.flac", 48_000, Channels::Stereo, 24_000..=24_000),
        ("tone-alac.m4a", 44_100, Channels::Stereo, 22_050..=22_050),
        (
            "tone.mp3",
            44_100,
            Channels::Stereo,
            22_050..=22_050 + 3_456,
        ),
        (
            "tone-aac.m4a",
            48_000,
            Channels::Mono,
            24_000..=24_000 + 3_072,
        ),
        (
            "tone.aac",
            44_100,
            Channels::Stereo,
            22_050..=22_050 + 3_072,
        ),
    ];
    let project = tempfile::tempdir().expect("a temporary folder");
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());

    let paths: Vec<PathBuf> = files.iter().map(|(name, ..)| media(name)).collect();
    drop_files(&mut harness, &paths);

    let sources = harness.state().project().sources();
    let imported: Vec<&str> = sources
        .iter()
        .map(|source| source.file_name.as_str())
        .collect();
    let names: Vec<&str> = files.iter().map(|(name, ..)| *name).collect();
    assert_eq!(imported, names, "every file became a Source, in order");
    for ((name, sample_rate, channels, length), source) in files.iter().zip(sources) {
        assert_eq!(source.sample_rate, *sample_rate, "{name}");
        assert_eq!(source.channels, *channels, "{name}");
        assert!(
            length.contains(&source.length.0),
            "{name} lasts {} frames",
            source.length.0
        );
        assert_eq!(
            std::fs::read(untitled_folder(project.path()).join("sources").join(name))
                .expect("the copy is readable"),
            std::fs::read(media(name)).expect("the original is readable"),
            "the copy of {name} has the original's bytes"
        );
    }
    assert!(
        harness
            .query_by_label_contains("can't be imported")
            .is_none()
    );
}

#[test]
fn m1_ac_02_drm_protected_files_are_refused_with_a_message() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    // A protected MPEG-4 file names its protection scheme in place of the codec in its
    // sample description: `drms` for Apple FairPlay, `enca` for Common Encryption.
    let aac = std::fs::read(media("tone-aac.m4a")).expect("the test file is readable");
    let codec = aac
        .windows(4)
        .position(|window| window == b"mp4a")
        .expect("the sample description names the AAC codec");
    let protect = |scheme: &[u8; 4], name: &str| {
        let mut bytes = aac.clone();
        bytes[codec..codec + 4].copy_from_slice(scheme);
        let path = files.path().join(name);
        std::fs::write(&path, bytes).expect("the test file is written");
        path
    };
    let fair_play = protect(b"drms", "Bought in 2006.m4a");
    let common = protect(b"enca", "Streamed.m4a");
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());

    drop_files(&mut harness, &[fair_play, common]);

    harness.get_by_label("Bought in 2006.m4a can't be imported: it is DRM-protected.");
    harness.get_by_label("Streamed.m4a can't be imported: it is DRM-protected.");
    assert!(harness.state().project().sources().is_empty());
    assert!(
        untitled_folders(project.path()).is_empty(),
        "no copy is made"
    );
}

/// Frames of `tests/media/noise-320k.mp3`: 40 MPEG frames of 1152 (checked with
/// `ffprobe -count_frames`).
const NOISE_MP3_FRAMES: u64 = 40 * 1152;

/// NFR-4 as a benchmark with a fixed threshold. Unoptimised code decodes far slower
/// than the app, so `cargo xtask ci` runs it alone under the `benchmark` profile. The
/// fastest of three imports meets the limit, so runner noise alone doesn't fail it.
#[test]
#[ignore = "benchmark: `cargo xtask ci` runs it optimised"]
fn m1_ac_03_a_15_minute_mp3_is_playable_within_3_s_of_the_import_starting() {
    const IMPORTS: usize = 3;
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(3);
    let files = tempfile::tempdir().expect("a temporary folder");
    // The 1 s noise file has no bit reservoir and no headers, so copies of it joined end
    // to end are one MP3 stream: as many as fit in 15 minutes at 44.1 kHz.
    let copies = 15 * 60 * 44_100 / NOISE_MP3_FRAMES;
    let noise = std::fs::read(media("noise-320k.mp3")).expect("the test file is readable");
    let long = files.path().join("Long set.mp3");
    std::fs::write(&long, noise.repeat(copies as usize)).expect("the test file is written");

    let times: Vec<_> = (0..IMPORTS)
        .map(|import| {
            let project = tempfile::tempdir().expect("a temporary folder");
            let device = SimulatedDevice::new();
            let mut harness = start_app_in(&device, project.path(), Vec::new());

            let started = std::time::Instant::now();
            drop_files(&mut harness, std::slice::from_ref(&long));
            let source = &harness.state().project().sources()[0];
            let playable = harness.state().is_playable(source.id);
            let elapsed = started.elapsed();
            // Printed before any check, so a failing run still shows the times so far.
            println!("M1-AC-03 import {} of {IMPORTS}: {elapsed:?}", import + 1);

            assert!(playable, "the Source is playable once the import returns");
            assert_eq!(source.length, SourceFrames(copies * NOISE_MP3_FRAMES));
            assert!(
                source.length.0 > 14 * 60 * 44_100 + 59 * 44_100,
                "the Source lasts more than 14:59"
            );
            elapsed
        })
        .collect();

    let best = *times.iter().min().expect("at least one import");
    println!("M1-AC-03 import time: {times:?}, best {best:?}");
    assert!(
        best < LIMIT,
        "the fastest of {IMPORTS} imports was playable after {best:?}, over the {LIMIT:?} limit"
    );
}

/// ⌘I's file dialog offers the file of every format a drop imports: WAV, AIFF, FLAC,
/// MP3, AAC/M4A and ALAC, as the test files of M1-AC-01 name them.
#[test]
fn m1_ac_04_the_import_dialog_offers_every_format_a_drop_imports() {
    let files = std::fs::read_dir(media("")).expect("the test media folder is readable");
    let mut checked = 0;
    for file in files {
        let path = file.expect("a test file").path();
        let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
            continue;
        };
        if extension == "sh" {
            continue;
        }
        assert!(
            s4mpler_app::IMPORT_EXTENSIONS.contains(&extension.to_lowercase().as_str()),
            "the dialog offers .{extension} files"
        );
        checked += 1;
    }
    for wav in ["wav", "wave"] {
        assert!(s4mpler_app::IMPORT_EXTENSIONS.contains(&wav), ".{wav}");
    }
    assert!(checked >= 7, "every test format is checked");
}

#[test]
fn m1_ac_04_command_i_imports_the_picked_files_as_a_drop_does() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let picked = vec![
        write_wav(files.path(), "a.wav", 48_000, 1, 4_800),
        write_wav(files.path(), "b.wav", 48_000, 2, 4_800),
    ];
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), picked);

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    harness.run();

    harness.get_by_label("a.wav, 0:00 · 48 kHz · mono · 0 Chops");
    harness.get_by_label("b.wav, 0:00 · 48 kHz · stereo · 0 Chops");
    assert_eq!(copied_sources(project.path()), ["a.wav", "b.wav"]);
}

#[test]
fn m1_ac_01_a_file_imported_twice_is_copied_under_a_new_name() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let wav = write_wav(files.path(), "kick.wav", 48_000, 1, 4_800);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());

    drop_files(&mut harness, std::slice::from_ref(&wav));
    drop_files(&mut harness, std::slice::from_ref(&wav));

    harness.get_by_label("kick.wav, 0:00 · 48 kHz · mono · 0 Chops");
    harness.get_by_label("kick 2.wav, 0:00 · 48 kHz · mono · 0 Chops");
    assert_eq!(copied_sources(project.path()), ["kick 2.wav", "kick.wav"]);
}

/// A file name in characters no bundled font has (Japanese, an emoji) is shown in the
/// Sources list and the Selected Chop panel, with a box for each such character, without
/// crashing the app.
#[test]
fn m1_ac_01_a_source_named_in_characters_no_bundled_font_has_is_shown() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let name = "ドラム 🥁 ⌘.wav";
    let wav = write_wav(files.path(), name, 48_000, 1, 48_000);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in_drawing_missing_glyphs(&device, project.path(), Vec::new());

    drop_files(&mut harness, std::slice::from_ref(&wav));
    harness.get_by_label(&format!("{name}, 0:01 · 48 kHz · mono · 0 Chops"));
    // A range of the Source, made into a Chop on the selected Pad A1.
    let overview = harness.get_by_label("Overview").rect().shrink(8.0);
    let y = overview.center().y;
    harness.hover_at(egui::pos2(overview.left(), y));
    harness.step();
    harness.drag_at(egui::pos2(overview.left(), y));
    harness.step();
    harness.hover_at(egui::pos2(overview.center().x, y));
    harness.step();
    harness.drop_at(egui::pos2(overview.center().x, y));
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();

    harness.get_by_label(&format!("{name}, 0:01 · 48 kHz · mono · 1 Chop"));
    assert!(
        harness.get_all_by_label(name).next().is_some(),
        "the Selected Chop panel names the Source"
    );
}

#[test]
fn m1_ac_02_files_that_are_too_long_too_wide_or_not_audio_are_refused_with_a_message() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    // 15 minutes and one frame at 1 kHz.
    let long = write_wav(files.path(), "Long set.wav", 1_000, 1, 900_001);
    let wide = write_wav(files.path(), "Street ambience.wav", 48_000, 6, 4_800);
    let noise = files.path().join("notes.wav");
    std::fs::write(&noise, b"these are not the samples you are looking for")
        .expect("the test file is written");
    let fine = write_wav(files.path(), "fine.wav", 48_000, 1, 4_800);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());

    drop_files(&mut harness, &[long, wide, noise, fine]);

    harness.get_by_label(
        "Long set.wav can't be imported: it lasts 15:00.001; s4mpler takes Sources of up to 15 minutes.",
    );
    harness.get_by_label(
        "Street ambience.wav can't be imported: it has 6 channels; s4mpler takes mono or stereo.",
    );
    harness.get_by_label("notes.wav can't be imported: it is not audio s4mpler can decode.");
    harness.get_by_label("fine.wav, 0:00 · 48 kHz · mono · 0 Chops");
    let sources = harness.state().project().sources();
    assert_eq!(sources.len(), 1, "only the decodable file became a Source");
    assert_eq!(copied_sources(project.path()), ["fine.wav"]);
}

/// Writes a WAV file of `frames` frames of 8-bit mono silence at 48 kHz into `folder`,
/// byte by byte (hound would take long, unoptimised, for 15 minutes).
fn write_silent_wav(folder: &Path, name: &str, frames: u32) -> PathBuf {
    let mut bytes = Vec::with_capacity(44 + frames as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + frames).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes()); // bytes per second
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // bytes per frame
    bytes.extend_from_slice(&8_u16.to_le_bytes()); // bits per sample
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&frames.to_le_bytes());
    // 8-bit WAV samples are unsigned; 128 is silence.
    bytes.resize(44 + frames as usize, 128);
    let path = folder.join(name);
    std::fs::write(&path, bytes).expect("the test WAV is written");
    path
}

#[test]
fn m1_ac_26_sources_over_2_gb_in_memory_warn_once() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    // 15 minutes of mono at the device's 48 kHz: 43.2 million frames, held as 32-bit
    // float once as decoded (172.8 MB) and once as the stereo copy the engine plays
    // (345.6 MB), so 518.4 MB a Source.
    let long = write_silent_wav(files.path(), "Long set.wav", 43_200_000);
    let short = write_wav(files.path(), "kick.wav", 48_000, 1, 4_800);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    let warning = "The Sources of this Project take 2.07 GB of memory, over 2 GB; \
                   the Mac may run short of memory.";

    // Three take 1.56 GB.
    for _ in 0..3 {
        drop_files(&mut harness, std::slice::from_ref(&long));
    }
    assert!(harness.query_by_label_contains("GB of memory").is_none());
    // Four take 2.07 GB.
    drop_files(&mut harness, std::slice::from_ref(&long));
    harness.get_by_label(warning);
    // Still over 2 GB, but the warning came once this session.
    drop_files(&mut harness, std::slice::from_ref(&short));
    assert!(harness.query_by_label_contains("GB of memory").is_none());
    assert_eq!(harness.state().project().sources().len(), 5);
}

/// Undoes the last edit with ⌘Z.
fn undo(harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
}

/// Presses Space in the Chop View, which plays the shown Source or stops it.
fn press_space(harness: &mut egui_kittest::Harness<'_, s4mpler_app::App>) {
    harness.key_press(egui::Key::Space);
    harness.run();
}

/// Whether `played` holds only silence.
fn is_silent(played: &[[f32; 2]]) -> bool {
    played.iter().flatten().all(|&sample| sample == 0.0)
}

#[test]
fn m1_ac_21_undoing_the_import_of_the_playing_shown_source_stops_it_and_shows_the_first_source() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let kick = write_wav(files.path(), "kick.wav", 48_000, 2, 48_000);
    let looped = write_wav(files.path(), "loop.wav", 48_000, 2, 48_000 * 4);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    drop_files(&mut harness, &[kick]);
    drop_files(&mut harness, &[looped]);
    press_space(&mut harness);
    assert!(!is_silent(&device.render_buffer()), "loop.wav plays");

    undo(&mut harness);

    assert_eq!(harness.state().project().sources().len(), 1);
    assert!(
        is_shown(&harness.get_by_label("kick.wav, 0:01 · 48 kHz · stereo · 0 Chops")),
        "the first Source left is shown"
    );
    device.render_buffer();
    assert!(is_silent(&device.render_buffer()), "loop.wav stopped");
    harness.run();
    assert_eq!(
        harness.get_by_label("Playhead").accesskit_node().value(),
        Some("0:00.000".to_owned()),
        "the playhead is at the start of kick.wav"
    );
}

#[test]
fn m1_ac_21_undoing_the_import_of_the_only_source_while_it_plays_stops_it_and_shows_none() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let looped = write_wav(files.path(), "loop.wav", 48_000, 2, 48_000 * 4);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    drop_files(&mut harness, &[looped]);
    press_space(&mut harness);
    assert!(!is_silent(&device.render_buffer()), "loop.wav plays");

    undo(&mut harness);

    assert!(harness.state().project().sources().is_empty());
    harness.get_by_label(
        "No Source shown · import one with File > Import or drop files on the window",
    );
    assert!(
        harness.query_by_label("Playhead").is_none(),
        "the Chop View shows no Source"
    );
    device.render_buffer();
    assert!(is_silent(&device.render_buffer()), "loop.wav stopped");
}

#[test]
fn m1_ac_21_undoing_the_import_of_another_source_leaves_the_shown_source_playing() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let looped = write_wav(files.path(), "loop.wav", 48_000, 2, 48_000 * 4);
    let kick = write_wav(files.path(), "kick.wav", 48_000, 2, 48_000);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    drop_files(&mut harness, &[looped]);
    drop_files(&mut harness, &[kick]);
    let label = "loop.wav, 0:04 · 48 kHz · stereo · 0 Chops";
    harness.get_by_label(label).click();
    harness.run();
    press_space(&mut harness);
    device.render_buffer();

    undo(&mut harness);

    assert_eq!(harness.state().project().sources().len(), 1);
    assert!(
        is_shown(&harness.get_by_label(label)),
        "loop.wav is still shown"
    );
    assert!(!is_silent(&device.render_buffer()), "loop.wav still plays");
}

#[test]
fn m1_ac_21_undoing_and_redoing_the_import_of_another_source_leave_the_playhead_alone() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let looped = write_wav(files.path(), "loop.wav", 48_000, 2, 48_000 * 4);
    let kick = write_wav(files.path(), "kick.wav", 48_000, 2, 48_000);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    drop_files(&mut harness, &[looped]);
    drop_files(&mut harness, &[kick]);
    let label = "loop.wav, 0:04 · 48 kHz · stereo · 0 Chops";
    harness.get_by_label(label).click();
    harness.run();
    harness.get_by_label("Overview").click();
    harness.run();
    let playhead = |harness: &egui_kittest::Harness<'_, s4mpler_app::App>| {
        harness.get_by_label("Playhead").accesskit_node().value()
    };
    let middle = Some("0:02.000".to_owned());
    assert_eq!(playhead(&harness), middle, "the middle of a 4 s Source");

    undo(&mut harness);
    assert!(
        is_shown(&harness.get_by_label(label)),
        "loop.wav is still shown"
    );
    assert_eq!(playhead(&harness), middle, "the undo leaves the playhead");

    harness.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    harness.run();
    assert_eq!(
        harness.state().project().sources().len(),
        2,
        "kick.wav is back"
    );
    assert!(
        is_shown(&harness.get_by_label(label)),
        "loop.wav is still shown"
    );
    assert_eq!(playhead(&harness), middle, "the redo leaves the playhead");
    assert!(is_silent(&device.render_buffer()), "nothing plays");
}

#[test]
fn m1_ac_21_redoing_the_import_of_the_only_source_shows_it_again() {
    let files = tempfile::tempdir().expect("a temporary folder");
    let project = tempfile::tempdir().expect("a temporary folder");
    let looped = write_wav(files.path(), "loop.wav", 48_000, 2, 48_000 * 4);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, project.path(), Vec::new());
    drop_files(&mut harness, &[looped]);
    undo(&mut harness);

    harness.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    harness.run();

    assert!(
        is_shown(&harness.get_by_label("loop.wav, 0:04 · 48 kHz · stereo · 0 Chops")),
        "loop.wav is shown again"
    );
    assert_eq!(
        harness.get_by_label("Playhead").accesskit_node().value(),
        Some("0:00.000".to_owned()),
        "the playhead is at the start of loop.wav"
    );
}
