//! The Project, its edits and its `project.json` (ADR-0006).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::{
    Bank, Bars, Chop, Hit, PADS_PER_BANK, Pad, PadId, PadSettings, Pattern, PatternId,
    ProjectTempo, Repeats, SongEntry, Source, SourceFrames, SourceId, Swing, Ticks, TimeSignature,
    Velocity, Volume,
};

/// The `schema_version` this build writes. It also reads every earlier one.
pub const SCHEMA_VERSION: u32 = 2;

/// How many Patterns a Project can hold.
pub const MAX_PATTERNS: usize = 99;

/// How many Song Entries the Song can hold.
pub const MAX_SONG_ENTRIES: usize = 256;

/// The longest a Hit can last: the length of the longest Pattern, 4 bars of 5/4.
pub const MAX_HIT_LENGTH: Ticks = Ticks(19_200);

/// Name of the Project file inside a Project folder.
pub(crate) const PROJECT_FILE: &str = "project.json";
/// Folders every Project folder holds (ADR-0006).
pub(crate) const SOURCES_FOLDER: &str = "sources";
pub(crate) const RECORDINGS_FOLDER: &str = "recordings";
/// Folder of a Project folder that holds the recovery copy of `project.json`.
pub(crate) const RECOVERY_FOLDER: &str = ".recovery";

/// The domain model of one Project: its Sources, its 64 Pads with their Chops and Pad
/// Settings, its Patterns, the Song, the Project Tempo and the Metronome volume. It
/// changes only through [`Edit`]s applied by `OpenProject`.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    metadata: BTreeMap<String, String>,
    sources: Vec<Source>,
    pads: Vec<Pad>,
    /// 1 to [`MAX_PATTERNS`] of them.
    patterns: Vec<Pattern>,
    /// Every Song Entry plays a Pattern of `patterns`.
    song: Vec<SongEntry>,
    tempo: ProjectTempo,
    metronome_volume: Volume,
}

/// One undoable edit of a Project.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Adds a Source. Its id must be unused; take it from [`Project::next_source_id`].
    AddSource(Source),
    /// Creates `chop` on the Pad that [`Project::pad_for_new_chop`] gives for
    /// `selected` and `bank`.
    CreateChop {
        chop: Chop,
        selected: PadId,
        bank: Bank,
    },
    /// Moves the boundaries of the Chop on `pad`.
    SetChopBoundaries {
        pad: PadId,
        start: SourceFrames,
        end: SourceFrames,
    },
    /// Removes the Chop of `pad`; its Pad Settings stay.
    DeleteChop { pad: PadId },
    /// Swaps the Chops and Pad Settings of two Pads. Onto an empty Pad, this moves the
    /// Chop and its Pad Settings there and leaves `from` empty with default Pad
    /// Settings.
    MovePad { from: PadId, to: PadId },
    /// Replaces the Pad Settings of `pad`.
    SetPadSettings { pad: PadId, settings: PadSettings },
    /// Adds an empty Pattern after the others, with the id that
    /// [`Project::next_pattern_id`] gives.
    CreatePattern,
    /// Adds a copy of a Pattern after the last one, with the id that
    /// [`Project::next_pattern_id`] gives and "copy" added to its name.
    DuplicatePattern(PatternId),
    /// Renames a Pattern. Names need not be unique.
    RenamePattern { pattern: PatternId, name: String },
    /// Removes a Pattern and its Song Entries. The last Pattern can't be removed.
    DeletePattern(PatternId),
    /// Sets the length of a Pattern and removes the Hits past its new end.
    SetPatternBars { pattern: PatternId, bars: Bars },
    /// Sets the Time Signature of a Pattern and removes the Hits past its new end.
    SetTimeSignature {
        pattern: PatternId,
        time_signature: TimeSignature,
    },
    /// Replaces the Swing of a Pattern. Its Hits keep their positions.
    SetSwing { pattern: PatternId, swing: Swing },
    /// Adds `hit` to a Pattern. It starts before the Pattern ends, lasts 1 to
    /// [`MAX_HIT_LENGTH`] ticks, and its Pad has no Hit at the same tick.
    AddHit { pattern: PatternId, hit: Hit },
    /// Removes the Hit of `pad` at `tick`.
    RemoveHit {
        pattern: PatternId,
        pad: PadId,
        tick: Ticks,
    },
    /// Sets the velocity of the Hit of `pad` at `tick`.
    SetHitVelocity {
        pattern: PatternId,
        pad: PadId,
        tick: Ticks,
        velocity: Velocity,
    },
    /// Sets the length of the Hit of `pad` at `tick`, 1 to [`MAX_HIT_LENGTH`] ticks.
    SetHitLength {
        pattern: PatternId,
        pad: PadId,
        tick: Ticks,
        length: Ticks,
    },
    /// Adds a Song Entry after the others.
    AddSongEntry(SongEntry),
    /// Adds a Song Entry at `index` of [`Project::song`], before the one there.
    InsertSongEntry { index: usize, entry: SongEntry },
    /// Removes the Song Entry at an index of [`Project::song`].
    RemoveSongEntry(usize),
    /// Moves the Song Entry at index `from` of [`Project::song`] to index `to`. `to` is
    /// its index after the move; the others keep their order.
    MoveSongEntry { from: usize, to: usize },
    /// Sets how many times the Song Entry at `index` of [`Project::song`] repeats.
    SetSongEntryRepeats { index: usize, repeats: Repeats },
    /// Sets the Project Tempo.
    SetProjectTempo(ProjectTempo),
    /// Sets how loud the Metronome clicks.
    SetMetronomeVolume(Volume),
}

/// What an edit did besides what it asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    /// How many Hits it removed because they were past the Pattern's new end.
    pub hits_past_end: usize,
}

/// Why an edit was refused. A refused edit leaves the Project unchanged.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("a Source with id {0:?} already exists")]
    DuplicateSource(SourceId),
    #[error("no Source with id {0:?}")]
    UnknownSource(SourceId),
    #[error("a Chop must start before it ends and end within its Source")]
    InvalidChopBoundaries,
    #[error("all 64 Pads hold Chops")]
    AllPadsHoldChops,
    #[error("Pad {0:?} holds no Chop")]
    NoChop(PadId),
    #[error("a Project holds at most {MAX_PATTERNS} Patterns")]
    TooManyPatterns,
    #[error(
        "no id is left for a new Pattern: a Pattern has the highest one, {}",
        u32::MAX
    )]
    NoPatternIdLeft,
    #[error("no Pattern with id {0:?}")]
    UnknownPattern(PatternId),
    #[error("the last Pattern can't be deleted")]
    LastPattern,
    #[error("tick {} is past the Pattern's end", .0.0)]
    HitPastEnd(Ticks),
    #[error("Pad {pad:?} already has a Hit at tick {}", tick.0)]
    DuplicateHit { pad: PadId, tick: Ticks },
    #[error("Pad {pad:?} has no Hit at tick {}", tick.0)]
    NoHit { pad: PadId, tick: Ticks },
    #[error("a Hit lasts 1 to {} ticks, not {}", MAX_HIT_LENGTH.0, .0.0)]
    InvalidHitLength(Ticks),
    #[error("a Song holds at most {MAX_SONG_ENTRIES} Song Entries")]
    TooManySongEntries,
    #[error("the Song has no Song Entry at index {0}")]
    NoSongEntry(usize),
}

/// What restores a Project to its state before an edit.
#[derive(Clone, Debug)]
pub(crate) enum Undo {
    RemoveSource(SourceId),
    RestorePads(Vec<(PadId, Pad)>),
    RemovePattern(PatternId),
    RestoreDeletedPattern {
        index: usize,
        pattern: Pattern,
        /// The Song when it still had the Song Entries of `pattern`.
        song: Vec<SongEntry>,
    },
    RestorePattern {
        pattern: Pattern,
        /// How many of its Hits the edit removed because they were past the new end.
        hits_past_end: usize,
    },
    RestoreSong(Vec<SongEntry>),
    RestoreTempo(ProjectTempo),
    RestoreMetronomeVolume(Volume),
}

impl Undo {
    /// What the edit this undoes did besides what it asked for.
    pub(crate) fn applied(&self) -> Applied {
        Applied {
            hits_past_end: match self {
                Self::RestorePattern { hits_past_end, .. } => *hits_past_end,
                _ => 0,
            },
        }
    }
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    /// An empty Project: no Sources, 64 empty Pads with default Pad Settings, one
    /// empty Pattern, an empty Song, and the default Project Tempo and Metronome volume.
    #[must_use]
    pub fn new() -> Self {
        Self {
            metadata: BTreeMap::new(),
            sources: Vec::new(),
            pads: vec![Pad::default(); PadId::all().count()],
            patterns: vec![Pattern::new(PatternId(0), "Pattern 1".into())],
            song: Vec::new(),
            tempo: ProjectTempo::default(),
            metronome_volume: Volume::default(),
        }
    }

    /// Free-form metadata kept in `project.json`, independent of the app.
    #[must_use]
    pub fn metadata(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }

    /// The Sources, in the order they were added.
    #[must_use]
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// The Source with `id`, if any.
    #[must_use]
    pub fn source(&self, id: SourceId) -> Option<&Source> {
        self.sources.iter().find(|source| source.id == id)
    }

    /// An id no Source of this Project uses, or `None` when a Source has the highest one
    /// there is.
    #[must_use]
    pub fn next_source_id(&self) -> Option<SourceId> {
        next_id(self.sources.iter().map(|source| source.id.0)).map(SourceId)
    }

    /// The Pad at `id`.
    #[must_use]
    pub fn pad(&self, id: PadId) -> &Pad {
        &self.pads[id.index()]
    }

    /// The Patterns in order: at least one and at most [`MAX_PATTERNS`].
    #[must_use]
    pub fn patterns(&self) -> &[Pattern] {
        &self.patterns
    }

    /// The Pattern with `id`, if any.
    #[must_use]
    pub fn pattern(&self, id: PatternId) -> Option<&Pattern> {
        self.patterns.iter().find(|pattern| pattern.id == id)
    }

    /// The id the next Pattern created gets, or `None` when a Pattern has the highest one
    /// there is. No Pattern of this Project uses it.
    #[must_use]
    pub fn next_pattern_id(&self) -> Option<PatternId> {
        next_id(self.patterns.iter().map(|pattern| pattern.id.0)).map(PatternId)
    }

    /// The Song: its Song Entries in the order they play.
    #[must_use]
    pub fn song(&self) -> &[SongEntry] {
        &self.song
    }

    /// The Project Tempo.
    #[must_use]
    pub fn tempo(&self) -> ProjectTempo {
        self.tempo
    }

    /// How loud the Metronome clicks.
    #[must_use]
    pub fn metronome_volume(&self) -> Volume {
        self.metronome_volume
    }

    /// "Pattern" and the lowest number that makes a name no Pattern has.
    fn new_pattern_name(&self) -> String {
        (1..)
            .map(|number| format!("Pattern {number}"))
            .find(|name| self.patterns.iter().all(|pattern| pattern.name != *name))
            .expect("there are more numbers than Patterns")
    }

    /// Where a new Chop goes: `selected` if it is empty, otherwise the next empty Pad
    /// after `selected` in `bank`, then the following Banks in order, wrapping from D
    /// to A. `None` when all 64 Pads hold Chops.
    #[must_use]
    pub fn pad_for_new_chop(&self, selected: PadId, bank: Bank) -> Option<PadId> {
        if self.pad(selected).chop.is_none() {
            return Some(selected);
        }
        let all: Vec<PadId> = PadId::all().collect();
        let first = if selected.bank() == bank {
            selected.index() + 1
        } else {
            PadId::new(bank, 1).map_or(0, PadId::index)
        };
        (0..all.len())
            .map(|offset| all[(first + offset) % all.len()])
            .find(|&pad| self.pad(pad).chop.is_none())
    }

    /// Applies `edit` and returns what undoes it, or refuses it and changes nothing.
    pub(crate) fn apply(&mut self, edit: &Edit) -> Result<Undo, EditError> {
        match edit {
            Edit::AddSource(source) => {
                if self.source(source.id).is_some() {
                    return Err(EditError::DuplicateSource(source.id));
                }
                self.sources.push(source.clone());
                Ok(Undo::RemoveSource(source.id))
            }
            Edit::CreateChop {
                chop,
                selected,
                bank,
            } => {
                self.check_chop(chop)?;
                let pad = self
                    .pad_for_new_chop(*selected, *bank)
                    .ok_or(EditError::AllPadsHoldChops)?;
                Ok(self.change_pads(&[pad], |pads| pads[0].chop = Some(*chop)))
            }
            Edit::SetChopBoundaries { pad, start, end } => {
                let chop = self.pad(*pad).chop.ok_or(EditError::NoChop(*pad))?;
                let chop = Chop {
                    start: *start,
                    end: *end,
                    ..chop
                };
                self.check_chop(&chop)?;
                Ok(self.change_pads(&[*pad], |pads| pads[0].chop = Some(chop)))
            }
            Edit::DeleteChop { pad } => {
                self.pad(*pad).chop.ok_or(EditError::NoChop(*pad))?;
                Ok(self.change_pads(&[*pad], |pads| pads[0].chop = None))
            }
            Edit::MovePad { from, to } => {
                let from_pad = self.pad(*from).clone();
                // Onto an empty Pad this is a move: `from` is left empty, with default
                // Pad Settings (M1-AC-31), not with the settings `to` had.
                let to_pad = match self.pad(*to) {
                    Pad { chop: None, .. } => Pad::default(),
                    pad => pad.clone(),
                };
                Ok(self.change_pads(&[*from, *to], |pads| {
                    pads[0] = to_pad;
                    pads[1] = from_pad;
                }))
            }
            Edit::SetPadSettings { pad, settings } => {
                Ok(self.change_pads(&[*pad], |pads| pads[0].settings = *settings))
            }
            Edit::CreatePattern => {
                let id = self.next_pattern_id().ok_or(EditError::NoPatternIdLeft)?;
                let pattern = Pattern::new(id, self.new_pattern_name());
                self.add_pattern(pattern)
            }
            Edit::DuplicatePattern(id) => {
                let index = self.pattern_index(*id)?;
                let original = &self.patterns[index];
                let copy = Pattern {
                    id: self.next_pattern_id().ok_or(EditError::NoPatternIdLeft)?,
                    name: format!("{} copy", original.name),
                    ..original.clone()
                };
                self.add_pattern(copy)
            }
            Edit::RenamePattern { pattern, name } => self.change_pattern(*pattern, |pattern| {
                pattern.name.clone_from(name);
                Ok(())
            }),
            Edit::DeletePattern(id) => {
                let index = self.pattern_index(*id)?;
                if self.patterns.len() == 1 {
                    return Err(EditError::LastPattern);
                }
                let song = self.song.clone();
                self.song.retain(|entry| entry.pattern != *id);
                Ok(Undo::RestoreDeletedPattern {
                    index,
                    pattern: self.patterns.remove(index),
                    song,
                })
            }
            Edit::SetPatternBars { pattern, bars } => self.change_pattern(*pattern, |pattern| {
                pattern.bars = *bars;
                Ok(())
            }),
            Edit::SetTimeSignature {
                pattern,
                time_signature,
            } => self.change_pattern(*pattern, |pattern| {
                pattern.time_signature = *time_signature;
                Ok(())
            }),
            Edit::SetSwing { pattern, swing } => self.change_pattern(*pattern, |pattern| {
                pattern.swing = *swing;
                Ok(())
            }),
            Edit::AddHit { pattern, hit } => {
                self.change_pattern(*pattern, |pattern| insert_hit(pattern, *hit))
            }
            Edit::RemoveHit { pattern, pad, tick } => self.change_pattern(*pattern, |pattern| {
                let index = existing_hit(pattern, *pad, *tick)?;
                pattern.hits.remove(index);
                Ok(())
            }),
            Edit::SetHitVelocity {
                pattern,
                pad,
                tick,
                velocity,
            } => self.change_pattern(*pattern, |pattern| {
                let index = existing_hit(pattern, *pad, *tick)?;
                pattern.hits[index].velocity = *velocity;
                Ok(())
            }),
            Edit::SetHitLength {
                pattern,
                pad,
                tick,
                length,
            } => self.change_pattern(*pattern, |pattern| {
                check_hit_length(*length)?;
                let index = existing_hit(pattern, *pad, *tick)?;
                pattern.hits[index].length = *length;
                Ok(())
            }),
            Edit::AddSongEntry(entry) => self.insert_song_entry(self.song.len(), *entry),
            Edit::InsertSongEntry { index, entry } => self.insert_song_entry(*index, *entry),
            Edit::RemoveSongEntry(index) => self.change_song(|song| {
                check_song_index(song, *index)?;
                song.remove(*index);
                Ok(())
            }),
            Edit::MoveSongEntry { from, to } => self.change_song(|song| {
                check_song_index(song, *from)?;
                check_song_index(song, *to)?;
                let entry = song.remove(*from);
                song.insert(*to, entry);
                Ok(())
            }),
            Edit::SetSongEntryRepeats { index, repeats } => self.change_song(|song| {
                check_song_index(song, *index)?;
                song[*index].repeats = *repeats;
                Ok(())
            }),
            Edit::SetProjectTempo(tempo) => Ok(Undo::RestoreTempo(std::mem::replace(
                &mut self.tempo,
                *tempo,
            ))),
            Edit::SetMetronomeVolume(volume) => Ok(Undo::RestoreMetronomeVolume(
                std::mem::replace(&mut self.metronome_volume, *volume),
            )),
        }
    }

    /// Reverts the edit that returned `undo`.
    pub(crate) fn revert(&mut self, undo: Undo) {
        match undo {
            Undo::RemoveSource(id) => self.sources.retain(|source| source.id != id),
            Undo::RestorePads(pads) => {
                for (id, pad) in pads {
                    self.pads[id.index()] = pad;
                }
            }
            Undo::RemovePattern(id) => self.patterns.retain(|pattern| pattern.id != id),
            Undo::RestoreDeletedPattern {
                index,
                pattern,
                song,
            } => {
                self.patterns.insert(index, pattern);
                self.song = song;
            }
            Undo::RestorePattern { pattern, .. } => {
                let index = self
                    .pattern_index(pattern.id)
                    .expect("an edit of a Pattern leaves it in the Project");
                self.patterns[index] = pattern;
            }
            Undo::RestoreSong(song) => self.song = song,
            Undo::RestoreTempo(tempo) => self.tempo = tempo,
            Undo::RestoreMetronomeVolume(volume) => self.metronome_volume = volume,
        }
    }

    /// The position of the Pattern with `id` in the list.
    fn pattern_index(&self, id: PatternId) -> Result<usize, EditError> {
        self.patterns
            .iter()
            .position(|pattern| pattern.id == id)
            .ok_or(EditError::UnknownPattern(id))
    }

    /// Applies `change` to the Pattern with `id`, removes the Hits past its end if it got
    /// shorter, and returns what restores the original. When `change` fails, the Pattern
    /// stays as it was.
    fn change_pattern(
        &mut self,
        id: PatternId,
        change: impl FnOnce(&mut Pattern) -> Result<(), EditError>,
    ) -> Result<Undo, EditError> {
        let index = self.pattern_index(id)?;
        let mut changed = self.patterns[index].clone();
        change(&mut changed)?;
        let (length, hits) = (changed.length(), changed.hits.len());
        changed.hits.retain(|hit| hit.tick < length);
        let hits_past_end = hits - changed.hits.len();
        Ok(Undo::RestorePattern {
            pattern: std::mem::replace(&mut self.patterns[index], changed),
            hits_past_end,
        })
    }

    /// Adds `entry` to the Song at `index`, which may be just past the last one.
    fn insert_song_entry(&mut self, index: usize, entry: SongEntry) -> Result<Undo, EditError> {
        self.pattern_index(entry.pattern)?;
        if self.song.len() == MAX_SONG_ENTRIES {
            return Err(EditError::TooManySongEntries);
        }
        self.change_song(|song| {
            if index > song.len() {
                return Err(EditError::NoSongEntry(index));
            }
            song.insert(index, entry);
            Ok(())
        })
    }

    /// Applies `change` to the Song and returns what restores the original. When `change`
    /// fails, the Song stays as it was.
    fn change_song(
        &mut self,
        change: impl FnOnce(&mut Vec<SongEntry>) -> Result<(), EditError>,
    ) -> Result<Undo, EditError> {
        let mut changed = self.song.clone();
        change(&mut changed)?;
        Ok(Undo::RestoreSong(std::mem::replace(
            &mut self.song,
            changed,
        )))
    }

    /// Adds a new `pattern` after the last one, unless the Project is full.
    fn add_pattern(&mut self, pattern: Pattern) -> Result<Undo, EditError> {
        if self.patterns.len() == MAX_PATTERNS {
            return Err(EditError::TooManyPatterns);
        }
        let id = pattern.id;
        self.patterns.push(pattern);
        Ok(Undo::RemovePattern(id))
    }

    /// Hands copies of the Pads at `ids` to `change`, stores them back in that order,
    /// and returns what restores the originals.
    fn change_pads(&mut self, ids: &[PadId], change: impl FnOnce(&mut [Pad])) -> Undo {
        let before: Vec<(PadId, Pad)> = ids.iter().map(|&id| (id, self.pad(id).clone())).collect();
        let mut pads: Vec<Pad> = before.iter().map(|(_, pad)| pad.clone()).collect();
        change(&mut pads);
        for (&id, pad) in ids.iter().zip(pads) {
            self.pads[id.index()] = pad;
        }
        // Restore in reverse so a Pad listed twice ends in its original state.
        Undo::RestorePads(before.into_iter().rev().collect())
    }

    fn check_chop(&self, chop: &Chop) -> Result<(), EditError> {
        let source = self
            .source(chop.source)
            .ok_or(EditError::UnknownSource(chop.source))?;
        if chop.start < chop.end && chop.end <= source.length {
            Ok(())
        } else {
            Err(EditError::InvalidChopBoundaries)
        }
    }

    /// Writes this Project into `folder` (`<Name>.s4mpler/`): `project.json`, and the
    /// `sources/` and `recordings/` folders, created if missing. A recovery copy in the
    /// folder is removed: `project.json` is now the newest state.
    pub fn save(&self, folder: &Path) -> Result<(), ProjectFileError> {
        for sub in [SOURCES_FOLDER, RECORDINGS_FOLDER] {
            let path = folder.join(sub);
            fs::create_dir_all(&path).map_err(|error| ProjectFileError::io(&path, error))?;
        }
        self.write_json(folder)?;
        Self::discard_recovery(folder)
    }

    /// Removes the recovery copy of the Project in `folder`, if it has one.
    pub fn discard_recovery(folder: &Path) -> Result<(), ProjectFileError> {
        let recovery = folder.join(RECOVERY_FOLDER);
        match fs::remove_dir_all(&recovery) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(ProjectFileError::io(&recovery, error))
            }
            _ => Ok(()),
        }
    }

    /// Whether `path` is the folder of the recovery copy of the Project in `folder`, or is
    /// inside it, symlinks resolved. Neither `path` nor the recovery copy need exist.
    #[must_use]
    pub fn is_in_recovery_folder(folder: &Path, path: &Path) -> bool {
        let (Ok(folder), Some(path)) = (folder.canonicalize(), resolve(path)) else {
            return false;
        };
        // A Mac's disk ignores case unless it was formatted not to.
        path.strip_prefix(folder)
            .ok()
            .and_then(|inside| inside.components().next())
            .is_some_and(|first| first.as_os_str().eq_ignore_ascii_case(RECOVERY_FOLDER))
    }

    /// Writes this Project as the recovery copy of the Project in `folder`:
    /// `.recovery/project.json`. The saved `project.json` stays as it is.
    pub fn save_recovery(&self, folder: &Path) -> Result<(), ProjectFileError> {
        let recovery = folder.join(RECOVERY_FOLDER);
        fs::create_dir_all(&recovery).map_err(|error| ProjectFileError::io(&recovery, error))?;
        self.write_json(&recovery)
    }

    /// Whether `folder` holds a recovery copy written after its `project.json`, or a
    /// recovery copy and no `project.json`.
    #[must_use]
    pub fn has_newer_recovery(folder: &Path) -> bool {
        let modified = |path: PathBuf| fs::metadata(path).and_then(|meta| meta.modified()).ok();
        match (
            modified(folder.join(RECOVERY_FOLDER).join(PROJECT_FILE)),
            modified(folder.join(PROJECT_FILE)),
        ) {
            (Some(recovery), Some(saved)) => recovery > saved,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// Reads the recovery copy of the Project in `folder`.
    pub fn load_recovery(folder: &Path) -> Result<Self, ProjectFileError> {
        Self::load(&folder.join(RECOVERY_FOLDER))
    }

    /// Writes `project.json` into `folder`, beside it first and then renamed, so a crash
    /// never leaves half a file.
    fn write_json(&self, folder: &Path) -> Result<(), ProjectFileError> {
        let mut json = serde_json::to_string_pretty(&self.to_file())
            .expect("a Project always serializes: every map key is a string");
        json.push('\n');
        let path = folder.join(PROJECT_FILE);
        let partial = folder.join(format!("{PROJECT_FILE}.partial"));
        fs::write(&partial, json).map_err(|error| ProjectFileError::io(&partial, error))?;
        fs::rename(&partial, &path).map_err(|error| ProjectFileError::io(&path, error))
    }

    /// Reads the Project saved in `folder`.
    pub fn load(folder: &Path) -> Result<Self, ProjectFileError> {
        let path = folder.join(PROJECT_FILE);
        let json = fs::read_to_string(&path).map_err(|error| ProjectFileError::io(&path, error))?;
        Self::from_json(&json)
    }

    fn from_json(json: &str) -> Result<Self, ProjectFileError> {
        #[derive(Deserialize)]
        struct Version {
            schema_version: u32,
        }
        let version: Version = serde_json::from_str(json)?;
        let file: ProjectFile = match version.schema_version {
            1 => serde_json::from_str::<ProjectFileV1>(json)?.into(),
            SCHEMA_VERSION => serde_json::from_str(json)?,
            other => return Err(ProjectFileError::UnsupportedSchemaVersion(other)),
        };
        let mut project = Self {
            metadata: file.metadata,
            patterns: Vec::new(),
            tempo: file.tempo_tenths,
            metronome_volume: file.metronome_volume,
            ..Self::new()
        };
        for source in file.sources {
            project.apply(&Edit::AddSource(source))?;
        }
        let pads = Bank::ALL.into_iter().zip(file.banks.into_array());
        for (bank, bank_pads) in pads {
            for (number, pad) in (1..=PADS_PER_BANK).zip(bank_pads) {
                if let Some(chop) = &pad.chop {
                    project.check_chop(chop)?;
                }
                let id = PadId::new(bank, number).expect("1 to 16 is a Pad number");
                project.pads[id.index()] = pad;
            }
        }
        if file.patterns.is_empty() {
            return Err(ProjectFileError::NoPattern);
        }
        for mut pattern in file.patterns {
            if project.pattern(pattern.id).is_some() {
                return Err(ProjectFileError::DuplicatePatternId(pattern.id));
            }
            for hit in std::mem::take(&mut pattern.hits) {
                insert_hit(&mut pattern, hit)?;
            }
            project.add_pattern(pattern)?;
        }
        for entry in file.song {
            project.apply(&Edit::AddSongEntry(entry))?;
        }
        Ok(project)
    }

    fn to_file(&self) -> ProjectFile {
        let bank = |bank: Bank| -> [Pad; 16] {
            std::array::from_fn(|i| {
                let number = u8::try_from(i + 1).expect("a Bank has 16 Pads");
                let id = PadId::new(bank, number).expect("1 to 16 is a Pad number");
                self.pad(id).clone()
            })
        };
        ProjectFile {
            schema_version: SCHEMA_VERSION,
            metadata: self.metadata.clone(),
            sources: self.sources.clone(),
            banks: Banks {
                a: bank(Bank::A),
                b: bank(Bank::B),
                c: bank(Bank::C),
                d: bank(Bank::D),
            },
            patterns: self.patterns.clone(),
            song: self.song.clone(),
            tempo_tenths: self.tempo,
            metronome_volume: self.metronome_volume,
        }
    }
}

/// The id after the highest of `ids`, if there is one.
fn next_id(ids: impl Iterator<Item = u32>) -> Option<u32> {
    ids.max().map_or(Some(0), |highest| highest.checked_add(1))
}

/// Adds `hit` to `pattern` in its place, unless it breaks a limit of [`Edit::AddHit`].
fn insert_hit(pattern: &mut Pattern, hit: Hit) -> Result<(), EditError> {
    let Hit { pad, tick, .. } = hit;
    if tick >= pattern.length() {
        return Err(EditError::HitPastEnd(tick));
    }
    check_hit_length(hit.length)?;
    match pattern.find_hit(pad, tick) {
        Ok(_) => Err(EditError::DuplicateHit { pad, tick }),
        Err(index) => {
            pattern.hits.insert(index, hit);
            Ok(())
        }
    }
}

/// The position of the Hit of `pad` at `tick` in `pattern`.
fn existing_hit(pattern: &Pattern, pad: PadId, tick: Ticks) -> Result<usize, EditError> {
    pattern
        .find_hit(pad, tick)
        .map_err(|_| EditError::NoHit { pad, tick })
}

fn check_song_index(song: &[SongEntry], index: usize) -> Result<(), EditError> {
    if index >= song.len() {
        return Err(EditError::NoSongEntry(index));
    }
    Ok(())
}

fn check_hit_length(length: Ticks) -> Result<(), EditError> {
    if !(Ticks(1)..=MAX_HIT_LENGTH).contains(&length) {
        return Err(EditError::InvalidHitLength(length));
    }
    Ok(())
}

/// `path` with the symlinks of the part of it that exists resolved.
pub(crate) fn resolve(path: &Path) -> Option<PathBuf> {
    let (existing, resolved) = path
        .ancestors()
        .find_map(|ancestor| Some((ancestor, ancestor.canonicalize().ok()?)))?;
    Some(resolved.join(path.strip_prefix(existing).ok()?))
}

/// Why a Project could not be saved or loaded.
#[derive(Debug, thiserror::Error)]
pub enum ProjectFileError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("project.json is not valid: {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "project.json has schema version {0}; this version of s4mpler reads up to version \
         {SCHEMA_VERSION}"
    )]
    UnsupportedSchemaVersion(u32),
    #[error("project.json holds no Pattern")]
    NoPattern,
    #[error("project.json is not consistent: two Patterns have the id {}", .0.0)]
    DuplicatePatternId(PatternId),
    #[error("project.json is not consistent: {0}")]
    Inconsistent(#[from] EditError),
}

impl ProjectFileError {
    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }
}

/// `project.json`, schema version 2.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    schema_version: u32,
    metadata: BTreeMap<String, String>,
    sources: Vec<Source>,
    banks: Banks,
    patterns: Vec<Pattern>,
    song: Vec<SongEntry>,
    tempo_tenths: ProjectTempo,
    // Without this, serde reads a missing volume as `null`, which is silence.
    #[serde(deserialize_with = "Volume::deserialize")]
    metronome_volume: Volume,
}

/// `project.json`, schema version 1: before Patterns and the Song.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFileV1 {
    #[serde(rename = "schema_version")]
    _schema_version: u32,
    metadata: BTreeMap<String, String>,
    sources: Vec<Source>,
    banks: Banks,
}

/// Migrates to version 2 with the sequencer data of a new Project.
impl From<ProjectFileV1> for ProjectFile {
    fn from(file: ProjectFileV1) -> Self {
        Self {
            metadata: file.metadata,
            sources: file.sources,
            banks: file.banks,
            ..Project::new().to_file()
        }
    }
}

/// The 16 Pads of each Bank, Pad 1 first.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Banks {
    #[serde(rename = "A")]
    a: [Pad; 16],
    #[serde(rename = "B")]
    b: [Pad; 16],
    #[serde(rename = "C")]
    c: [Pad; 16],
    #[serde(rename = "D")]
    d: [Pad; 16],
}

impl Banks {
    fn into_array(self) -> [[Pad; 16]; 4] {
        [self.a, self.b, self.c, self.d]
    }
}
