//! The Song Entries of the Song, with the ranges of the M2 spec.

use serde::{Deserialize, Serialize};

use crate::pad::bounded;
use crate::{OutOfRange, PatternId};

bounded!(
    /// How many times a Song Entry plays its Pattern, 1 to 99.
    Repeats(u8, "u8"),
    "repeats",
    1,
    99,
    1
);

/// One Pattern and how many times it repeats in the Song.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SongEntry {
    /// A Pattern of the Project.
    pub pattern: PatternId,
    pub repeats: Repeats,
}
