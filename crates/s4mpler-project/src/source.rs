//! Sources and Chops.

use serde::{Deserialize, Serialize};

/// Identifies a Source within its Project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceId(pub u32);

/// A position or length inside a Source, in frames at the Source's own sample rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceFrames(pub u64);

/// The content hash of a Source file, as written by the importer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ContentHash(pub String);

/// The channel layout of a Source. Sources with more than two channels are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub enum Channels {
    Mono,
    Stereo,
}

/// A channel count other than 1 or 2.
#[derive(Debug, thiserror::Error)]
#[error("{0} channels: a Source has one or two")]
pub struct UnsupportedChannels(u16);

impl TryFrom<u16> for Channels {
    type Error = UnsupportedChannels;

    fn try_from(count: u16) -> Result<Self, UnsupportedChannels> {
        match count {
            1 => Ok(Self::Mono),
            2 => Ok(Self::Stereo),
            other => Err(UnsupportedChannels(other)),
        }
    }
}

impl From<Channels> for u16 {
    fn from(channels: Channels) -> Self {
        match channels {
            Channels::Mono => 1,
            Channels::Stereo => 2,
        }
    }
}

/// An audio recording held in a Project, stored as a file in its `sources/` folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Unique within the Project; see `Project::next_source_id`.
    pub id: SourceId,
    /// Name of the file in the Project's `sources/` folder.
    pub file_name: String,
    pub content_hash: ContentHash,
    /// Frames per second of the file.
    pub sample_rate: u32,
    pub channels: Channels,
    /// Length in frames.
    pub length: SourceFrames,
}

/// A region of one Source, from `start` (inclusive) to `end` (exclusive), in Source frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chop {
    pub source: SourceId,
    pub start: SourceFrames,
    pub end: SourceFrames,
}
