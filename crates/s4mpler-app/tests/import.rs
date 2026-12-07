//! Seam 4 of ADR-0010: importing Sources into the app on a simulated audio device.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_project::{Channels, SourceFrames};
use support::{SimulatedDevice, start_app_in};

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

/// The files in the Project's `sources/` folder, sorted.
fn copied_sources(project: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(project.join("sources")) else {
        return Vec::new();
    };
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
    let project = project.path().join("Untitled.s4mpler");
    // 1.5 s of mono at 44.1 kHz.
    let wav = write_wav(files.path(), "Tone take 1.wav", 44_100, 1, 66_150);
    let device = SimulatedDevice::new();
    let mut harness = start_app_in(&device, &project, Vec::new());

    drop_files(&mut harness, std::slice::from_ref(&wav));

    let item = harness.get_by_label("Tone take 1.wav, 0:01.500 · 44.1 kHz · mono · 0 Chops");
    assert!(is_shown(&item), "the new Source is shown");
    let sources = harness.state().project().sources();
    assert_eq!(sources.len(), 1, "one Source in the Project");
    assert_eq!(sources[0].file_name, "Tone take 1.wav");
    assert_eq!(sources[0].sample_rate, 44_100);
    assert_eq!(sources[0].channels, Channels::Mono);
    assert_eq!(sources[0].length, SourceFrames(66_150));
    assert_eq!(copied_sources(&project), ["Tone take 1.wav"]);
    assert_eq!(
        std::fs::read(project.join("sources/Tone take 1.wav")).expect("the copy is readable"),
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

    let kick = "kick.wav, 0:00.500 · 48 kHz · stereo · 0 Chops";
    let looped = "loop.wav, 1:15.000 · 22.05 kHz · stereo · 0 Chops";
    assert!(!is_shown(&harness.get_by_label(kick)));
    assert!(is_shown(&harness.get_by_label(looped)));
    harness.get_by_label(kick).click();
    harness.run();
    assert!(is_shown(&harness.get_by_label(kick)));
    assert!(!is_shown(&harness.get_by_label(looped)));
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

    harness.get_by_label("a.wav, 0:00.100 · 48 kHz · mono · 0 Chops");
    harness.get_by_label("b.wav, 0:00.100 · 48 kHz · stereo · 0 Chops");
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

    harness.get_by_label("kick.wav, 0:00.100 · 48 kHz · mono · 0 Chops");
    harness.get_by_label("kick 2.wav, 0:00.100 · 48 kHz · mono · 0 Chops");
    assert_eq!(copied_sources(project.path()), ["kick 2.wav", "kick.wav"]);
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
    harness.get_by_label("fine.wav, 0:00.100 · 48 kHz · mono · 0 Chops");
    let sources = harness.state().project().sources();
    assert_eq!(sources.len(), 1, "only the decodable file became a Source");
    assert_eq!(copied_sources(project.path()), ["fine.wav"]);
}
