//! Importing audio files as Sources: decode, copy into the Project's `sources/` folder,
//! and describe the Source, or say why the file is refused.

use std::path::{Path, PathBuf};

use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_media::{DecodeError, SourceAudio};
use s4mpler_project::{Channels, ContentHash, Project, Source, SourceFrames};

/// The file extensions of every format s4mpler imports, for ⌘I's file dialog: WAV,
/// AIFF, FLAC, MP3, AAC (raw or in MPEG-4) and ALAC (in MPEG-4).
pub const IMPORT_EXTENSIONS: &[&str] = &[
    "wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "aac", "m4a", "mp4",
];

/// The folder of a Project that holds a copy of every imported file (ADR-0006).
const SOURCES_FOLDER: &str = "sources";

/// A file that became a Source: the Source to add to the Project, its decoded audio and
/// its copy at the engine rate.
pub struct Imported {
    pub source: Source,
    pub audio: SourceAudio,
    pub playback: StereoBuffer,
}

/// Decodes the file at `path` and copies it into `project_folder`'s `sources/` folder,
/// under a name no file there has yet. The Source gets the next free id of `project`;
/// its copy at the engine `rate` is converted while it decodes (NFR-4).
///
/// # Errors
///
/// The message to show when the file is refused, naming the file and the reason
/// (`design/README.md`, Content).
pub fn import(
    path: &Path,
    project: &Project,
    project_folder: &Path,
    rate: SampleRate,
) -> Result<Imported, String> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let refused = |reason: String| format!("{name} can't be imported: {reason}.");
    let id = project
        .next_source_id()
        .ok_or_else(|| refused("no id is left for a new Source in this Project".to_owned()))?;
    let bytes = std::fs::read(path).map_err(|err| refused(format!("it can't be read ({err})")))?;
    let content_hash = ContentHash(s4mpler_media::content_hash(&bytes));
    let extension = path.extension().and_then(|extension| extension.to_str());
    let (audio, playback) =
        SourceAudio::decode_playable(bytes, extension, rate).map_err(|err| {
            refused(match err {
                DecodeError::TooLong {
                    frames,
                    sample_rate,
                } => format!(
                    "it lasts {}; s4mpler takes Sources of up to 15 minutes",
                    format_time(frames, sample_rate)
                ),
                DecodeError::TooManyChannels(count) => {
                    format!("it has {count} channels; s4mpler takes mono or stereo")
                }
                DecodeError::DrmProtected => "it is DRM-protected".to_owned(),
                DecodeError::Undecodable(reason) => {
                    tracing::info!("{name} can't be decoded: {reason}");
                    "it is not audio s4mpler can decode".to_owned()
                }
            })
        })?;
    let channels = match audio.channels() {
        1 => Channels::Mono,
        _ => Channels::Stereo,
    };

    let folder = project_folder.join(SOURCES_FOLDER);
    let copy = free_path(&folder, &name);
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::copy(path, &copy))
        .map_err(|err| refused(format!("it can't be copied into the Project ({err})")))?;
    let file_name = copy
        .file_name()
        .expect("free_path names a file")
        .to_string_lossy()
        .into_owned();
    let source = Source {
        id,
        file_name,
        content_hash,
        sample_rate: audio.sample_rate(),
        channels,
        length: SourceFrames(audio.frames()),
    };
    Ok(Imported {
        source,
        audio,
        playback,
    })
}

/// `folder/name` if no file is there, otherwise `folder/<stem> 2.<extension>`, then 3, …
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let name = Path::new(name);
    let stem = name
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let extension = name
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    (2_u32..)
        .map(|number| folder.join(format!("{stem} {number}{extension}")))
        .find(|path| !path.exists())
        .expect("some number is free")
}

/// `frames` at `sample_rate` as `m:ss.mmm` (`design/README.md`, Content).
pub fn format_time(frames: u64, sample_rate: u32) -> String {
    let millis = frames * 1000 / u64::from(sample_rate.max(1));
    format!(
        "{}:{:02}.{:03}",
        millis / 60_000,
        millis / 1000 % 60,
        millis % 1000
    )
}

/// `frames` at `sample_rate` as `m:ss`, whole seconds, for the Sources list, where
/// `m:ss.mmm` leaves no room (`design/components/SourceItem.md`).
pub fn format_minutes(frames: u64, sample_rate: u32) -> String {
    let seconds = frames / u64::from(sample_rate.max(1));
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// `hz` as `Hz` under 1 kHz, then `kHz` (`design/README.md`, Content): `44.1 kHz`.
pub fn format_rate(hz: u32) -> String {
    if hz < 1000 {
        format!("{hz} Hz")
    } else {
        format!("{} kHz", f64::from(hz) / 1000.0)
    }
}
