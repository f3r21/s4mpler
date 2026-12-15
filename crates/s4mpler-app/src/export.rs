//! Exports of the open Project. The Export window comes with its UI ticket.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use s4mpler_engine::{MAX_MIXDOWN_TAIL, SampleRate, Song, SongEntry};
use s4mpler_media::WavFormat;
use s4mpler_project::{Pattern, Project, Repeats};

use crate::engine_mapping::{
    engine_hit, engine_pads_at, engine_pattern, engine_repeats, engine_tempo,
};
use crate::{LoadedSource, SourceAudio};

/// What an Export writes out: one pass of a Pattern, or the Song.
#[derive(Clone, Copy, Debug)]
pub enum Exported<'a> {
    Pattern(&'a Pattern),
    Song,
}

/// Writes `exported` of `project` to `path` as a MIDI file, with each Hit where the engine
/// plays it with Swing.
///
/// # Errors
///
/// The error of writing the file.
pub fn export_midi(project: &Project, exported: Exported<'_>, path: &Path) -> io::Result<()> {
    let entries = entries_of(project, exported);
    let engine: BTreeMap<_, _> = entries
        .iter()
        .map(|(pattern, _)| (pattern.id, engine_pattern(pattern)))
        .collect();
    let file = s4mpler_media::midi_file(project, entries, |pattern, hit| {
        engine[&pattern.id].swung_position(&engine_hit(hit))
    });
    std::fs::write(path, file)
}

/// The Patterns that `exported` of `project` plays, in order, each with how many times it
/// repeats: a Pattern once, or the Pattern of each Song Entry.
fn entries_of<'a>(project: &'a Project, exported: Exported<'a>) -> Vec<(&'a Pattern, Repeats)> {
    match exported {
        Exported::Pattern(pattern) => vec![(pattern, Repeats::MIN)],
        Exported::Song => project
            .song()
            .iter()
            .map(|entry| {
                let pattern = project
                    .pattern(entry.pattern)
                    .expect("a Song Entry's Pattern is in its Project");
                (pattern, entry.repeats)
            })
            .collect(),
    }
}

/// Writes `exported` of `project` as a Mixdown in `format` into `folder`, and returns the path
/// of the file, in place of any file there: the Pattern's name with `.wav` for a Pattern, and
/// `Song.wav` for the Song.
///
/// The engine renders it at `rate` and at the Project Tempo, with the Chops cut from
/// `sources`, the audio of the Project's Sources at their own rates: one pass of a Pattern, or
/// the whole Song from its first Song Entry. It ends as the Song ends by itself, and the tail
/// follows until the output stays below −90 dBFS for 100 ms, at most 10 s. Takes time and
/// allocates: never on the audio thread.
///
/// # Errors
///
/// Before it renders: [`io::ErrorKind::InvalidInput`] for a Song without Song Entries, and
/// [`io::ErrorKind::FileTooLarge`] when the Mixdown with the longest tail would be longer than a
/// WAV file in `format` holds. Otherwise, the error of writing the file.
pub fn export_mixdown(
    project: &Project,
    sources: &SourceAudio,
    exported: Exported<'_>,
    rate: SampleRate,
    format: WavFormat,
    folder: &Path,
) -> io::Result<PathBuf> {
    let entries = entries_of(project, exported);
    if entries.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the Song has no Song Entries",
        ));
    }
    let tempo = engine_tempo(project.tempo());
    let ticks: u64 = entries
        .iter()
        .map(|(pattern, repeats)| u64::from(pattern.length().0) * u64::from(repeats.get()))
        .sum();
    let seconds = ticks as f64 / tempo.ticks_per_second() + MAX_MIXDOWN_TAIL.as_secs_f64();
    if seconds * f64::from(rate.hz()) > format.max_frames() as f64 {
        let minutes = format.max_frames() as f64 / f64::from(rate.hz()) / 60.0;
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!(
                "the Mixdown, with a tail of up to {} s, would last longer than the {minutes:.0} \
                 minutes a WAV file in this format holds",
                MAX_MIXDOWN_TAIL.as_secs()
            ),
        ));
    }
    let mut loaded = sources
        .iter()
        .map(|(&id, audio)| {
            let audio = s4mpler_media::SourceAudio::from_stereo(audio);
            let playback = audio.playback_copy(rate);
            let source = LoadedSource {
                audio: Arc::new(audio),
                playback: Arc::new(playback),
                peaks: None,
                pending: None,
            };
            (id, source)
        })
        .collect();
    let pads = engine_pads_at(project, &mut loaded, rate);
    let entries = entries
        .into_iter()
        .map(|(pattern, repeats)| SongEntry {
            pattern: engine_pattern(pattern),
            repeats: engine_repeats(repeats),
        })
        .collect();
    let song = Song { entries };
    let audio = s4mpler_engine::render_mixdown(rate, &pads, song, tempo)
        .expect("the Chops are cut at the rate of the render");
    let name = match exported {
        Exported::Pattern(pattern) => pattern.name.as_str(),
        Exported::Song => "Song",
    };
    let path = folder.join(mixdown_file_name(name));
    s4mpler_media::write_wav(&path, &audio, format)?;
    Ok(path)
}

/// The longest file name macOS takes, in bytes of UTF-8.
const MAX_FILE_NAME: usize = 255;

/// The file name of the Mixdown named `name`: the name with `.wav`, with `-` in place of `/`,
/// which would name a folder, of `:`, which Finder shows as `/`, and of control characters,
/// NUL among them, which a path can't hold; without the dots and blanks it starts with, since
/// Finder hides a file whose name starts with a dot; cut to [`MAX_FILE_NAME`] bytes, and
/// `Pattern` when nothing is left.
fn mixdown_file_name(name: &str) -> String {
    const EXTENSION: &str = ".wav";
    let name = name.trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    let mut stem = String::new();
    for c in name.trim_end().chars() {
        let c = if c.is_control() || matches!(c, '/' | ':') {
            '-'
        } else {
            c
        };
        if stem.len() + c.len_utf8() + EXTENSION.len() > MAX_FILE_NAME {
            break;
        }
        stem.push(c);
    }
    if stem.is_empty() {
        stem.push_str("Pattern");
    }
    stem + EXTENSION
}
