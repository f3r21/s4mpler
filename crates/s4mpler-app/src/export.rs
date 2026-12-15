//! Exports of the open Project. The Export window comes with its UI ticket.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use s4mpler_project::{Pattern, Project, Repeats};

use crate::engine_mapping::{engine_hit, engine_pattern};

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
    let entries: Vec<(&Pattern, Repeats)> = match exported {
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
    };
    let engine: BTreeMap<_, _> = entries
        .iter()
        .map(|(pattern, _)| (pattern.id, engine_pattern(pattern)))
        .collect();
    let file = s4mpler_media::midi_file(project, entries, |pattern, hit| {
        engine[&pattern.id].swung_position(&engine_hit(hit))
    });
    std::fs::write(path, file)
}
