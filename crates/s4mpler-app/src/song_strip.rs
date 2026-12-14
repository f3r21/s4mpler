//! The Song strip at the bottom of the Play View (`design/screens/m2/play-view.png`): the
//! Song Entries, the commands that arrange them, Play Song and Play from Entry.

use std::collections::BTreeMap;

use eframe::egui::{self, Stroke};
use s4mpler_project::{
    Edit, HISTORY_DEPTH, MAX_SONG_ENTRIES, Pattern, PatternId, Project, Repeats, SongEntry,
};
use s4mpler_ui::{Button, Glyph, Readout, SongEntryBlock, SongEntryState};

use crate::audio::SongEntryProgress;
use crate::engine_mapping::{engine_pattern, engine_repeats, engine_tempo};
use crate::panels::at_right;
use crate::{App, PLAYHEAD_REFRESH};

/// Tells a Song Entry or a Pattern from every other one, also from its equals, wherever it
/// moves and when an undo brings it back. The Project knows an entry only by its place, and
/// gives the id of a deleted Pattern to a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key(u64);

/// What the Song strip knows besides the Project's Song. Not saved in the Project.
#[derive(Debug)]
pub(crate) struct SongStrip {
    entries: Entries,
    /// Those before each edit that can be undone and that changed them ([`changes_entries`]),
    /// oldest first.
    undo: Vec<Entries>,
    /// Those before each undo of such an edit, the most recent last.
    redo: Vec<Entries>,
    next_key: u64,
    /// The Song Entry the strip scrolls to, once.
    reveal: Option<Key>,
    /// What the engine plays; `None` while the Song doesn't play.
    playing: Option<PlayingSong>,
}

#[derive(Clone, Debug)]
struct Entries {
    /// One per Song Entry of the Project, in the same order.
    keys: Vec<Key>,
    /// One of `keys`.
    selected: Option<Key>,
    /// One per Pattern of the Project.
    patterns: BTreeMap<PatternId, Key>,
}

/// The Patterns of a Song, by their id.
type Patterns = BTreeMap<PatternId, Pattern>;

/// The Song as the engine has it.
#[derive(Debug)]
struct PlayingSong {
    /// The entries it started with, those moved or removed since included: the engine takes
    /// edited Patterns only with all of them, in this order.
    entries: Vec<(Key, SongEntry)>,
    /// The index in `entries` of the one that sounds.
    at: usize,
    /// The Patterns that sound, as they were in the Project when the engine got them.
    sounding: Patterns,
    /// The edited ones queued since, oldest first, each with its number from
    /// [`crate::audio::AudioOutput::queue_song`].
    queued: Vec<(u32, Patterns)>,
    /// Which Patterns it started with.
    patterns: BTreeMap<PatternId, Key>,
}

/// What the user asks of the strip.
#[derive(Clone, Copy, Debug)]
enum Asked {
    Play { from: usize },
    Select(usize),
    Add,
    Move { from: usize, to: usize },
    Repeat { index: usize, repeats: Repeats },
    Remove(usize),
}

/// The height of the Song strip.
pub(crate) fn height() -> f32 {
    let tokens = s4mpler_ui::tokens();
    let border = 2.0 * (tokens.space.s3 + tokens.size.stroke);
    border + tokens.size.control_h + tokens.space.s2 + SongEntryBlock::height()
}

/// The id of the block of the Song Entry with `key`, the same wherever it moves.
fn entry_id(Key(key): Key) -> egui::Id {
    egui::Id::unique(("song entry", key))
}

/// Whether `edit` changes which Song Entries or Patterns there are, or the entries' order.
fn changes_entries(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::AddSongEntry(_)
            | Edit::InsertSongEntry { .. }
            | Edit::RemoveSongEntry(_)
            | Edit::MoveSongEntry { .. }
            | Edit::CreatePattern
            | Edit::DuplicatePattern(_)
            | Edit::DeletePattern(_)
    )
}

impl SongStrip {
    /// The Song of `project`, with nothing selected or playing.
    pub(crate) fn new(project: &Project) -> Self {
        let mut strip = Self {
            entries: Entries {
                keys: Vec::new(),
                selected: None,
                patterns: BTreeMap::new(),
            },
            undo: Vec::new(),
            redo: Vec::new(),
            next_key: 0,
            reveal: None,
            playing: None,
        };
        for _ in project.song() {
            let key = strip.new_key();
            strip.entries.keys.push(key);
        }
        strip.follow_patterns(project);
        strip
    }

    fn new_key(&mut self) -> Key {
        let key = Key(self.next_key);
        self.next_key += 1;
        key
    }

    /// Keeps a key for each Pattern of `project`, which created or deleted at most one since.
    fn follow_patterns(&mut self, project: &Project) {
        let exists = |id: PatternId| project.pattern(id).is_some();
        self.entries.patterns.retain(|&id, _| exists(id));
        for pattern in project.patterns() {
            if !self.entries.patterns.contains_key(&pattern.id) {
                let key = self.new_key();
                self.entries.patterns.insert(pattern.id, key);
            }
        }
    }

    /// Follows `edit`, which was just applied and made `project`. `before` is the Song before
    /// it, which only [`Edit::DeletePattern`] needs.
    pub(crate) fn follow_edit(&mut self, edit: &Edit, before: &[SongEntry], project: &Project) {
        if !changes_entries(edit) {
            return;
        }
        if self.undo.len() == HISTORY_DEPTH {
            self.undo.remove(0);
        }
        self.undo.push(self.entries.clone());
        self.redo.clear();
        let mut selected = self.selected();
        let added = self.new_key();
        self.follow_patterns(project);
        let keys = &mut self.entries.keys;
        match edit {
            Edit::AddSongEntry(_) => keys.push(added),
            Edit::InsertSongEntry { index, .. } => keys.insert(*index, added),
            Edit::RemoveSongEntry(index) => {
                keys.remove(*index);
            }
            Edit::MoveSongEntry { from, to } => {
                let key = keys.remove(*from);
                keys.insert(*to, key);
            }
            Edit::DeletePattern(id) => {
                let goes = |entry: &&SongEntry| entry.pattern == *id;
                // The place among those that stay.
                selected = selected.map(|at| at - before[..at].iter().filter(goes).count());
                let mut entries = before.iter();
                keys.retain(|_| entries.next().is_some_and(|entry| entry.pattern != *id));
            }
            _ => {}
        }
        if let Some(at) = selected
            && self.selected().is_none()
        {
            // The one now in its place, or the last.
            let keys = &self.entries.keys;
            self.entries.selected = keys.get(at).or(keys.last()).copied();
        }
    }

    /// Follows the undo, or with `redo` the redo, of `edit`.
    pub(crate) fn follow_history(&mut self, edit: &Edit, redo: bool) {
        if !changes_entries(edit) {
            return;
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let entries = from.pop().expect("every such edit left its entries here");
        to.push(std::mem::replace(&mut self.entries, entries));
        self.reveal = self.entries.selected;
    }

    fn index_of(&self, key: Key) -> Option<usize> {
        self.entries.keys.iter().position(|&other| other == key)
    }

    /// The index in the Project's Song of the selected entry.
    fn selected(&self) -> Option<usize> {
        self.index_of(self.entries.selected?)
    }

    /// The index in the Project's Song of the entry that sounds; `None` also when it was
    /// removed.
    fn playing_entry(&self) -> Option<usize> {
        let playing = self.playing.as_ref()?;
        self.index_of(playing.entries[playing.at].0)
    }

    /// The Pattern whose pass sounds in the Song, as the engine plays it; `None` while the
    /// Song doesn't play.
    pub(crate) fn sounding(&self) -> Option<&Pattern> {
        let playing = self.playing.as_ref()?;
        playing.sounding.get(&playing.entries[playing.at].1.pattern)
    }

    /// The Pattern of the list whose pass sounds in the Song; `None` also when that one was
    /// deleted, even if a new Pattern got its id.
    pub(crate) fn sounding_in_list(&self) -> Option<PatternId> {
        let playing = self.playing.as_ref()?;
        let id = playing.entries[playing.at].1.pattern;
        (self.entries.patterns.get(&id) == playing.patterns.get(&id)).then_some(id)
    }
}

impl PlayingSong {
    /// The Patterns the engine got last.
    fn latest(&self) -> &Patterns {
        self.queued
            .last()
            .map_or(&self.sounding, |(_, patterns)| patterns)
    }

    /// The Song with `patterns`, as the engine plays it.
    fn engine_song(&self, patterns: &Patterns) -> s4mpler_engine::Song {
        let entry = |(_, entry): &(Key, SongEntry)| s4mpler_engine::SongEntry {
            pattern: engine_pattern(&patterns[&entry.pattern]),
            repeats: engine_repeats(entry.repeats),
        };
        s4mpler_engine::Song {
            entries: self.entries.iter().map(entry).collect(),
        }
    }

    /// The queued Song with `number` has started, if it is one.
    fn start_queued(&mut self, number: u32) {
        let mut numbers = self.queued.iter().map(|(number, _)| *number);
        if let Some(index) = numbers.position(|queued| queued == number)
            && let Some((_, started)) = self.queued.drain(..=index).next_back()
        {
            self.sounding = started;
        }
    }

    /// The Patterns to play from the next pass on, when some were edited in `project` since
    /// the engine got them. One that is not among `keys`, those of the Project, was deleted
    /// and stays as it was.
    fn edited(&self, project: &Project, keys: &BTreeMap<PatternId, Key>) -> Option<Patterns> {
        let latest = self.latest();
        let edited: Vec<&Pattern> = project
            .patterns()
            .iter()
            .filter(|pattern| {
                latest.get(&pattern.id).is_some_and(|last| last != *pattern)
                    && keys.get(&pattern.id) == self.patterns.get(&pattern.id)
            })
            .collect();
        if edited.is_empty() {
            return None;
        }
        let mut patterns = latest.clone();
        patterns.extend(
            edited
                .into_iter()
                .map(|pattern| (pattern.id, pattern.clone())),
        );
        Some(patterns)
    }
}

impl App {
    /// Plays the Song from its entry at index `from`, in place of what plays. Without an entry
    /// there, what plays stops.
    fn play_song(&mut self, from: usize) {
        self.record_held_presses();
        let project = self.project.project();
        if from >= project.song().len() {
            self.audio.stop_playback();
        } else {
            let patterns = project.patterns().iter();
            let in_song = |id| project.song().iter().any(|entry| entry.pattern == id);
            let keys = self.song.entries.keys.iter().copied();
            let playing = PlayingSong {
                entries: keys.zip(project.song().iter().copied()).collect(),
                at: from,
                sounding: patterns
                    .filter(|pattern| in_song(pattern.id))
                    .map(|pattern| (pattern.id, pattern.clone()))
                    .collect(),
                queued: Vec::new(),
                patterns: self.song.entries.patterns.clone(),
            };
            // Before the Song, so the Metronome is right from its first beat.
            self.play_transport_settings();
            let tempo = engine_tempo(self.transport_settings().tempo);
            let song = playing.engine_song(&playing.sounding);
            if self.audio.play_song(song, from, tempo) {
                self.song.playing = Some(playing);
            }
        }
        self.play_patterns();
        self.follow_song();
    }

    /// Keeps the engine and the strip in step: marks the entry that sounds, gives the engine
    /// the edited Patterns for the next pass, and stops the transport when the Song ended.
    /// Called every frame.
    pub(crate) fn follow_song(&mut self) {
        let progress = self.audio.song_progress();
        if !self.audio.song_plays() {
            self.song.playing = None;
            return;
        }
        // In the Chop View too, where nothing else may ask for a frame.
        self.egui_ctx.request_repaint_after(PLAYHEAD_REFRESH);
        let Some(playing) = &mut self.song.playing else {
            return;
        };
        if let Some(SongEntryProgress::Playing(at)) = progress {
            playing.at = at;
        }
        if let Some(started) = self.audio.started().filter(|started| started.heard) {
            playing.start_queued(started.number);
        }
        if let Some(patterns) = playing.edited(self.project.project(), &self.song.entries.patterns)
            && let Some(number) = self.audio.queue_song(playing.engine_song(&patterns))
        {
            playing.queued.push((number, patterns));
        }
    }

    /// Adds the current Pattern, once, after the selected entry or at the end, and selects the
    /// new entry.
    fn add_song_entry(&mut self) {
        let end = self.project.project().song().len();
        let index = self.song.selected().map_or(end, |selected| selected + 1);
        let entry = SongEntry {
            pattern: self.current_pattern().id,
            repeats: Repeats::default(),
        };
        if self.edit(Edit::InsertSongEntry { index, entry }).is_ok() {
            self.song.entries.selected = Some(self.song.entries.keys[index]);
            self.song.reveal = self.song.entries.selected;
        } else {
            // The current Pattern exists, and so does the place.
            self.say(format!(
                "A Song holds at most {MAX_SONG_ENTRIES} Song Entries."
            ));
        }
    }

    fn arrange_song(&mut self, asked: Asked) {
        let edit = match asked {
            Asked::Play { from } => return self.play_song(from),
            Asked::Select(index) => {
                self.song.entries.selected = Some(self.song.entries.keys[index]);
                return;
            }
            Asked::Add => return self.add_song_entry(),
            Asked::Move { from, to } => Edit::MoveSongEntry { from, to },
            Asked::Repeat { index, repeats } => Edit::SetSongEntryRepeats { index, repeats },
            Asked::Remove(index) => Edit::RemoveSongEntry(index),
        };
        self.edit(edit)
            .expect("the strip offers only what its Song Entries take");
        self.song.reveal = self.song.entries.selected;
    }

    /// Draws the Song strip and does what the user asks of it.
    pub(crate) fn song_strip(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let space = &tokens.space;
        let frame = egui::Frame::new()
            .fill(kit.colors.panel)
            .stroke(Stroke::new(tokens.size.stroke, kit.colors.line))
            .corner_radius(tokens.radius.r1)
            .inner_margin(egui::vec2(space.s4, space.s3));
        let asked = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::Vec2::splat(space.s2);
                let commands = ui.horizontal(|ui| self.song_commands(ui)).inner;
                self.song_entries(ui).or(commands)
            })
            .inner;
        if let Some(asked) = asked {
            self.arrange_song(asked);
            // Drawn above as it was before.
            ui.ctx().request_repaint();
        }
    }

    /// The row above the Song Entries: their count and every command.
    fn song_commands(&self, ui: &mut egui::Ui) -> Option<Asked> {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let song = self.project.project().song();
        let selected = self.song.selected();
        let mut asked = None;
        // Whether the button with the keyboard focus lost it because it is disabled now.
        let mut lost_focus = false;
        let mut button = |ui: &mut egui::Ui, button: Button<'_>, command: Option<Asked>| {
            let focused = ui.memory(egui::Memory::focused);
            let response = ui.add(button.enabled(command.is_some()));
            lost_focus |= command.is_none() && focused == Some(response.id);
            if response.clicked() {
                asked = command;
            }
            response.id
        };

        ui.label(tokens.text.label.job("SONG", kit.colors.text_4));
        let count = format!("{} / {MAX_SONG_ENTRIES}", song.len());
        ui.label(tokens.text.value_sm.job(&count, kit.colors.text_3));
        ui.add_space(tokens.space.s1);
        // Also for an empty Song, which stops what plays.
        let play = Button::new("PLAY SONG").glyph(Glyph::Play);
        button(ui, play, Some(Asked::Play { from: 0 }));
        let from = selected.map_or_else(
            || "PLAY FROM ENTRY".to_owned(),
            |index| format!("PLAY FROM ENTRY {}", index + 1),
        );
        let play_from = selected.map(|from| Asked::Play { from });
        button(ui, Button::new(&from), play_from);

        let mut add_id = None;
        at_right(ui, |ui| {
            let add = format!("ADD P{:02}", self.current_pattern_index() + 1);
            add_id = Some(button(ui, Button::new(&add), Some(Asked::Add)));
            let moved = |to: Option<usize>| {
                let (from, to) = (selected?, to.filter(|&to| to < song.len())?);
                Some(Asked::Move { from, to })
            };
            let left = moved(selected.and_then(|index| index.checked_sub(1)));
            let right = moved(selected.map(|index| index + 1));
            button(ui, Button::icon("Move left", Glyph::ArrowLeft), left);
            button(ui, Button::icon("Move right", Glyph::ArrowRight), right);

            ui.label(tokens.text.label.job("REPEATS", kit.colors.text_4));
            let repeats = selected.map(|index| song[index].repeats.get());
            let repeat = |repeats: Option<u8>| {
                let (index, repeats) = (selected?, Repeats::new(repeats?).ok()?);
                Some(Asked::Repeat { index, repeats })
            };
            let fewer = repeat(repeats.map(|repeats| repeats - 1));
            let more = repeat(repeats.map(|repeats| repeats + 1));
            button(ui, Button::icon("Fewer repeats", Glyph::Minus), fewer);
            let shown = repeats.map_or_else(String::new, |repeats| format!("×{repeats}"));
            let size = [tokens.component.song_repeats_w, tokens.size.control_h];
            ui.add_sized(size, Readout::new("Repeats", shown));
            button(ui, Button::icon("More repeats", Glyph::Plus), more);
            button(
                ui,
                Button::new("REMOVE").danger(),
                selected.map(Asked::Remove),
            );
        });
        let entry = self.song.entries.selected.map(entry_id);
        if lost_focus && let Some(next) = entry.or(add_id) {
            // Else the next Space would play or stop.
            ui.memory_mut(|memory| memory.request_focus(next));
        }
        asked
    }

    /// The Song Entries side by side; a click selects one.
    fn song_entries(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let project = self.project.project();
        let (selected, playing) = (self.song.selected(), self.song.playing_entry());
        let reveal = self.song.reveal.take();
        let size = egui::vec2(ui.available_width(), SongEntryBlock::height());
        let (_, room) = ui.allocate_space(size);
        let mut asked = None;
        // Room around the blocks for their focus rings, which the scroll area would cut.
        let ring = tokens.space.s1;
        let mut scrolling = ui.new_child(egui::UiBuilder::new().max_rect(room.expand(ring)));
        // A wheel scrolls the blocks too, which only go sideways.
        scrolling.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal()
            .id_salt("song entries")
            .content_margin(ring)
            .auto_shrink(false)
            .show(&mut scrolling, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = tokens.space.s1;
                    if project.song().is_empty() {
                        ui.label(tokens.text.body.job("No Song Entries", kit.colors.text_4));
                    }
                    let entries = project.song().iter().zip(&self.song.entries.keys);
                    for (index, (entry, key)) in entries.enumerate() {
                        let pattern = self
                            .pattern_index(entry.pattern)
                            .expect("every Song Entry plays a Pattern of the Project");
                        let state = SongEntryState {
                            number: index + 1,
                            name: project.patterns()[pattern].name.clone(),
                            pattern: pattern + 1,
                            repeats: entry.repeats.get(),
                            selected: selected == Some(index),
                            playing: playing == Some(index),
                        };
                        let response = ui.add(SongEntryBlock::new(entry_id(*key), &state));
                        if response.gained_focus() || reveal == Some(*key) {
                            let at_once = egui::style::ScrollAnimation::none();
                            response.scroll_to_me_animation(None, at_once);
                        }
                        if response.clicked() {
                            asked = Some(Asked::Select(index));
                        }
                    }
                });
            });
        asked
    }
}
