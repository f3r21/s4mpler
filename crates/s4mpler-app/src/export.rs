//! Exports of the open Project. The Export window comes with its UI ticket.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use s4mpler_engine::{
    FrameCount, MAX_MIXDOWN_TAIL, OutputFrame, PadEvent, Pads, ProjectTempo, RenderSettings,
    SampleRate, Song, SongEntry, StereoBuffer,
};
use s4mpler_media::WavFormat;
use s4mpler_project::{Channels, PadId, Pattern, Project, Repeats, SourceFrames, UNTITLED};

use crate::engine_mapping::{
    chops_of, engine_hit, engine_pad, engine_pads_at, engine_pattern, engine_repeats, engine_tempo,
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
    let Render { pads, song, tempo } = render_of(
        project,
        sources,
        entries_of(project, exported),
        rate,
        format,
    )?;
    let audio = s4mpler_engine::render_mixdown(rate, &pads, song, tempo)
        .expect("the Chops are cut at the rate of the render");
    let name = match exported {
        Exported::Pattern(pattern) => pattern.name.as_str(),
        Exported::Song => "Song",
    };
    let path = folder.join(file_name(name, ".wav", "Pattern"));
    s4mpler_media::write_wav(&path, &audio, Channels::Stereo, format, 0)?;
    Ok(path)
}

/// Writes `exported` of `project` as Stems in `format` into `folder`, and returns the paths of
/// the files in Pad order, in place of any files there: one for each Pad with at least one Hit
/// in `exported`, named after the Pad and its Chop, `A07-chop-07.wav` for Pad A7.
///
/// Each Stem is its Pad alone in the Mixdown with Master FX bypassed, and as long as that
/// Mixdown, tail included: every Pad plays as there, so Choke Groups and Voice stealing cut the
/// Pad's Voices as they do in the Mixdown, but only the Pad's own Voices sound. A Pad with Hits
/// but no Chop gets a silent Stem. The engine renders them as [`export_mixdown`] does. Takes
/// time and allocates: never on the audio thread.
///
/// # Errors
///
/// As [`export_mixdown`], before it renders; otherwise, the error of writing a file.
pub fn export_stems(
    project: &Project,
    sources: &SourceAudio,
    exported: Exported<'_>,
    rate: SampleRate,
    format: WavFormat,
    folder: &Path,
) -> io::Result<Vec<PathBuf>> {
    let entries = entries_of(project, exported);
    let played: BTreeSet<PadId> = entries
        .iter()
        .flat_map(|(pattern, _)| &pattern.hits)
        .map(|hit| hit.pad)
        .collect();
    let Render {
        mut pads,
        song,
        tempo,
    } = render_of(project, sources, entries, rate, format)?;
    // Until M6 the Master FX chain is empty, so this Mixdown is the one with Master FX bypassed.
    let length = s4mpler_engine::render_mixdown(rate, &pads, song.clone(), tempo)
        .expect("the Chops are cut at the rate of the render")
        .frames()
        .len();
    let settings = RenderSettings {
        sample_rate: rate,
        buffer_size: STEM_BUFFER,
        length: FrameCount(length),
    };
    let play = [PadEvent::PlaySong {
        song,
        from: 0,
        tempo,
        at: OutputFrame(0),
    }];
    // A Pad at −∞ dB still starts Voices that choke and steal others, but they are not heard.
    let volumes: Vec<_> = played
        .into_iter()
        .map(|pad| (pad, pads[engine_pad(pad)].settings.volume))
        .collect();
    for pad in s4mpler_engine::PadId::all() {
        pads[pad].settings.volume = f32::NEG_INFINITY;
    }
    let mut paths = Vec::with_capacity(volumes.len());
    // Each Stem draws dither of its own, so that summed they add it as independent noise.
    for (dither, (pad, volume)) in (0..).zip(volumes) {
        let id = engine_pad(pad);
        pads[id].settings.volume = volume;
        let audio = s4mpler_engine::render_offline(settings, &pads, &play)
            .expect("the Chops are cut at the rate of the render")
            .audio;
        pads[id].settings.volume = f32::NEG_INFINITY;
        let path = folder.join(pad_file_name(pad));
        s4mpler_media::write_wav(&path, &audio, Channels::Stereo, format, dither)?;
        paths.push(path);
    }
    Ok(paths)
}

/// Writes the Chop Files of `project` in `format` into `folder`, and returns their paths, in
/// place of any files there: a WAV file for each Pad that holds a Chop, in Pad order, named as
/// its Stem is, `A07-chop-07.wav` for Pad A7, then `<name>.sfz`, the SFZ file that maps them to
/// MIDI notes with their Pad Settings.
///
/// `sources` is the audio of the Project's Sources, each at its own rate. Each WAV file holds its
/// Chop's frames from there, before any Pad Setting, at its Source's rate and with its Source's
/// channels. A Chop with no audio in `sources`, because its Source is missing or ends before the
/// Chop starts, gets neither a file nor a region, as it plays nothing in a Mixdown. Allocates:
/// never on the audio thread.
///
/// # Errors
///
/// The error of writing a file.
pub fn export_chop_files(
    project: &Project,
    sources: &SourceAudio,
    name: &str,
    format: WavFormat,
    folder: &Path,
) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut regions = Vec::new();
    for (pad, chop) in chops_of(project) {
        let Some(audio) = sources.get(&chop.source) else {
            continue;
        };
        let channels = project
            .source(chop.source)
            .expect("a Chop's Source is in its Project")
            .channels;
        // Within the audio, should a decoder ever make a Source shorter than its Project records.
        let length = audio.frames().len();
        let at = |frame: SourceFrames| usize::try_from(frame.0).map_or(length, |f| f.min(length));
        let frames = audio.frames()[at(chop.start)..at(chop.end)].to_vec();
        if frames.is_empty() {
            continue;
        }
        let file = pad_file_name(pad);
        let path = folder.join(&file);
        // Each Chop File draws dither of its own, as each Stem does.
        let dither = paths.len() as u64;
        let chop = StereoBuffer::new(audio.sample_rate(), frames);
        s4mpler_media::write_wav(&path, &chop, channels, format, dither)?;
        paths.push(path);
        regions.push((pad, project.pad(pad).settings, file));
    }
    let sfz = s4mpler_media::sfz_file(regions);
    let path = folder.join(file_name(name, ".sfz", UNTITLED));
    std::fs::write(&path, sfz)?;
    paths.push(path);
    Ok(paths)
}

/// Frames per call to the engine in a Stem. The audio is the same at any buffer size.
const STEM_BUFFER: FrameCount = FrameCount(1_024);

/// What the engine renders for an Export: the Pads, with their Chops at the render rate, and the
/// Song that plays them at its tempo.
struct Render {
    pads: Pads,
    song: Song,
    tempo: ProjectTempo,
}

/// What the engine renders at `rate` for an Export of `entries` of `project` in `format`, with
/// the Chops cut from `sources`, the audio of the Project's Sources at their own rates.
///
/// # Errors
///
/// [`io::ErrorKind::InvalidInput`] for a Song without Song Entries, and
/// [`io::ErrorKind::FileTooLarge`] when the audio with the longest tail would be longer than a
/// WAV file in `format` holds.
fn render_of(
    project: &Project,
    sources: &SourceAudio,
    entries: Vec<(&Pattern, Repeats)>,
    rate: SampleRate,
    format: WavFormat,
) -> io::Result<Render> {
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
                "the audio, with a tail of up to {} s, would last longer than the {minutes:.0} \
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
    Ok(Render {
        pads,
        song: Song { entries },
        tempo,
    })
}

/// The file name of the Stem and of the Chop File of `pad`: the Pad and the name of its Chop,
/// `chop-` and the Pad's number in its Bank, with that number in two digits both times, so that
/// the files sort in Pad order: `A07-chop-07.wav` for Pad A7.
fn pad_file_name(pad: PadId) -> String {
    let number = pad.number();
    format!("{:?}{number:02}-chop-{number:02}.wav", pad.bank())
}

/// The longest file name macOS takes, in bytes of UTF-8.
const MAX_FILE_NAME: usize = 255;

/// The file name of the file named `name`, a Mixdown or an SFZ file: the name with `extension`,
/// with `-` in place of `/`, which would name a folder, of `:`, which Finder shows as `/`, and
/// of control characters, NUL among them, which a path can't hold; without the dots and blanks
/// it starts with, since Finder hides a file whose name starts with a dot; cut to
/// [`MAX_FILE_NAME`] bytes, and `fallback` when nothing is left.
fn file_name(name: &str, extension: &str, fallback: &str) -> String {
    let name = name.trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    let mut stem = String::new();
    for c in name.trim_end().chars() {
        let c = if c.is_control() || matches!(c, '/' | ':') {
            '-'
        } else {
            c
        };
        if stem.len() + c.len_utf8() + extension.len() > MAX_FILE_NAME {
            break;
        }
        stem.push(c);
    }
    if stem.is_empty() {
        stem.push_str(fallback);
    }
    stem + extension
}
