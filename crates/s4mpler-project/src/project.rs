//! The Project, its edits and its `project.json` (ADR-0006).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::{Bank, Chop, PADS_PER_BANK, Pad, PadId, PadSettings, Source, SourceFrames, SourceId};

/// The `schema_version` this build writes and reads.
pub const SCHEMA_VERSION: u32 = 1;

/// Name of the Project file inside a Project folder.
pub(crate) const PROJECT_FILE: &str = "project.json";
/// Folders every Project folder holds (ADR-0006).
pub(crate) const SOURCES_FOLDER: &str = "sources";
pub(crate) const RECORDINGS_FOLDER: &str = "recordings";
/// Folder of a Project folder that holds the recovery copy of `project.json`.
pub(crate) const RECOVERY_FOLDER: &str = ".recovery";

/// The domain model of one Project: its Sources and its 64 Pads with their Chops and
/// Pad Settings. It changes only through [`Edit`]s applied by `OpenProject`.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    metadata: BTreeMap<String, String>,
    sources: Vec<Source>,
    pads: Vec<Pad>,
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
}

/// What restores a Project to its state before an edit.
#[derive(Clone, Debug)]
pub(crate) enum Undo {
    RemoveSource(SourceId),
    RestorePads(Vec<(PadId, Pad)>),
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    /// An empty Project: no Sources, and 64 empty Pads with default Pad Settings.
    #[must_use]
    pub fn new() -> Self {
        Self {
            metadata: BTreeMap::new(),
            sources: Vec::new(),
            pads: vec![Pad::default(); PadId::all().count()],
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

    /// An id no Source of this Project uses.
    #[must_use]
    pub fn next_source_id(&self) -> SourceId {
        SourceId(self.sources.iter().map(|s| s.id.0 + 1).max().unwrap_or(0))
    }

    /// The Pad at `id`.
    #[must_use]
    pub fn pad(&self, id: PadId) -> &Pad {
        &self.pads[id.index()]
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
        }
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
        if version.schema_version != SCHEMA_VERSION {
            return Err(ProjectFileError::UnsupportedSchemaVersion(
                version.schema_version,
            ));
        }
        let file: ProjectFile = serde_json::from_str(json)?;
        let mut project = Self::new();
        project.metadata = file.metadata;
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
        }
    }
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
    #[error("project.json has schema version {0}; this version of s4mpler reads version 1")]
    UnsupportedSchemaVersion(u32),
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

/// `project.json`, schema version 1.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    schema_version: u32,
    metadata: BTreeMap<String, String>,
    sources: Vec<Source>,
    banks: Banks,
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
