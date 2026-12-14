//! The Pattern list on the left of the Play View (`design/screens/m2/play-view.png`): which
//! Pattern is current, which plays and which comes next, and New, Duplicate, Rename and
//! Delete.

use eframe::egui;
use s4mpler_project::{Edit, EditError, MAX_PATTERNS, Pattern, PatternId, Project, Ticks};
use s4mpler_ui::{Button, PatternItem, PatternItemState};

use crate::audio::Started;
use crate::engine_mapping::engine_pattern;
use crate::overdub::Overdub;
use crate::{App, PLAYHEAD_REFRESH};

/// Which Patterns the Play View shows and the engine plays. Not saved in the Project.
#[derive(Debug)]
pub(crate) struct PatternChoice {
    /// The Pattern shown, which Play plays and the list's buttons act on; always one of the
    /// Project.
    current: PatternId,
    /// The Pattern due at the end of the pass, tagged NEXT, when it is not the one that
    /// sounds. It is `current` only after the one that sounds was deleted.
    next: Option<PatternId>,
    /// What the engine plays; `None` while no Pattern plays.
    playing: Option<PlayingPattern>,
    /// The Pattern the list scrolls to, once.
    reveal: Option<PatternId>,
}

/// The Patterns the engine has, as they were in the Project when it got them.
#[derive(Debug)]
struct PlayingPattern {
    /// The one whose pass sounds.
    sounding: Pattern,
    /// Set while the one that sounds is not in the Project. A new Pattern can get its id, so
    /// the id alone doesn't tell.
    deleted: Option<Deleted>,
    /// Those queued since, oldest first, each with its number from
    /// [`crate::audio::AudioOutput::queue_pattern`]. The last one plays from the next pass on,
    /// unless an earlier one has started that was not heard yet.
    queued: Vec<(u32, Pattern)>,
    /// What the engine plays from which pass on, oldest first, also before it is heard.
    passes: Vec<Pass>,
    overdub: Overdub,
}

/// What the passes of a Pattern are, from one on until those of the next [`Pass`].
#[derive(Clone, Copy, Debug)]
struct Pass {
    first: u32,
    pattern: PatternId,
    length: Ticks,
}

/// A Pattern deleted while it sounds.
#[derive(Debug)]
struct Deleted {
    /// As it was in the Project, to know it when an undo brings it back.
    pattern: Pattern,
    /// [`PatternChoice::next`] was filled in for it, not chosen by the user.
    replaced: bool,
}

impl PatternChoice {
    /// The first Pattern of `project`, with nothing playing.
    pub(crate) fn new(project: &Project) -> Self {
        Self {
            current: project.patterns()[0].id,
            next: None,
            playing: None,
            reveal: None,
        }
    }

    /// The Pattern whose pass sounds, or whose Count-in does, as the engine plays it; `None`
    /// while none plays.
    pub(crate) fn sounding(&self) -> Option<&Pattern> {
        self.playing.as_ref().map(|playing| &playing.sounding)
    }

    /// The Pattern of the list whose pass sounds; `None` also when that one was deleted.
    pub(crate) fn sounding_in_list(&self) -> Option<PatternId> {
        let playing = self.playing.as_ref()?;
        playing.deleted.is_none().then_some(playing.sounding.id)
    }

    /// Overdub into what plays; `None` while no Pattern plays.
    pub(crate) fn overdub(&self) -> Option<&Overdub> {
        self.playing.as_ref().map(|playing| &playing.overdub)
    }

    pub(crate) fn overdub_mut(&mut self) -> Option<&mut Overdub> {
        self.playing.as_mut().map(|playing| &mut playing.overdub)
    }

    /// The Pattern due at the end of the pass or of the Count-in: the one that plays, unless
    /// another was chosen.
    pub(crate) fn due(&self) -> PatternId {
        self.next.unwrap_or(self.current)
    }

    fn pass(&self, pass: u32) -> Option<Pass> {
        let mut passes = self.playing.as_ref()?.passes.iter().rev();
        passes.find(|started| started.first <= pass).copied()
    }

    /// The Pattern that the engine plays in its pass `pass`, one it has started; `None` when it
    /// was deleted meanwhile.
    pub(crate) fn in_pass(&self, pass: u32) -> Option<PatternId> {
        let id = self.pass(pass)?.pattern;
        let deleted = self.playing.as_ref()?.deleted.as_ref();
        (deleted.is_none_or(|deleted| deleted.pattern.id != id)).then_some(id)
    }

    /// The length of the engine's pass `pass`, one it has started, also if its Pattern was
    /// edited meanwhile.
    pub(crate) fn pass_length(&self, pass: u32) -> Ticks {
        self.pass(pass).map_or(Ticks(0), |pass| pass.length)
    }

    /// From the start of the engine's pass `from` to that of `to`. The Count-in, 0, counts
    /// from its end, where pass 1 starts.
    pub(crate) fn ticks_between(&self, from: u32, to: u32) -> Ticks {
        let passes = from.max(1)..to.max(1);
        Ticks(passes.map(|pass| self.pass_length(pass).0).sum())
    }

    /// The engine has started what `started` says, if it is a queued Pattern, heard or not.
    pub(crate) fn pass_started(&mut self, started: Started) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        let mut queued = playing.queued.iter();
        if let Some((_, pattern)) = queued.find(|(number, _)| *number == started.number)
            && playing
                .passes
                .last()
                .is_none_or(|last| last.first != started.pass)
        {
            playing.passes.push(Pass {
                first: started.pass,
                pattern: pattern.id,
                length: pattern.length(),
            });
        }
    }

    /// Plays `pattern`, the current one, from its start.
    pub(crate) fn start(&mut self, pattern: Pattern) {
        self.playing = Some(PlayingPattern {
            passes: vec![Pass {
                first: 0,
                pattern: pattern.id,
                length: pattern.length(),
            }],
            sounding: pattern,
            deleted: None,
            queued: Vec::new(),
            overdub: Overdub::default(),
        });
    }

    /// Nothing plays any more: a Pattern that was due next becomes current at once.
    fn stop(&mut self) {
        self.playing = None;
        if let Some(next) = self.next.take() {
            self.current = next;
        }
    }

    /// Makes `id` current at once, or due at the end of the pass while another one plays.
    fn choose(&mut self, id: PatternId) {
        if self.playing.is_none() || self.sounding_in_list() == Some(id) {
            self.current = id;
            self.next = None;
            return;
        }
        self.next = Some(id);
        if let Some(deleted) = self.deleted() {
            deleted.replaced = false;
        }
    }

    fn deleted(&mut self) -> Option<&mut Deleted> {
        self.playing.as_mut()?.deleted.as_mut()
    }

    /// The queued Pattern with `number` has started, if it is one: it is the current one.
    fn start_queued(&mut self, number: u32, project: &Project) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        let queued = playing.queued.iter();
        let Some(index) = queued.map(|(number, _)| *number).position(|n| n == number) else {
            return;
        };
        let (_, started) = playing
            .queued
            .drain(..=index)
            .next_back()
            .expect("the range ends with the Pattern found");
        let id = started.id;
        playing.sounding = started.clone();
        playing.deleted = None;
        if project.pattern(id).is_some() {
            self.current = id;
            if self.next == Some(id) {
                self.next = None;
            }
        } else {
            self.replace_deleted(started);
        }
    }

    /// `pattern`, which sounds, is not in the Project any more: the current one is due next
    /// unless the user chose another.
    fn replace_deleted(&mut self, pattern: Pattern) {
        let replaced = self.next.is_none();
        self.next = self.next.or(Some(self.current));
        if let Some(playing) = &mut self.playing {
            playing.deleted = Some(Deleted { pattern, replaced });
        }
    }

    /// Keeps to the Patterns `project` has after an edit, an undo or a redo. `at` is where
    /// the current one, `before`, was in the list: the one due next takes its place if it is
    /// gone, or else the one now there, or the last.
    fn keep_to(&mut self, project: &Project, at: usize, before: Pattern) {
        if let Some(overdub) = self.overdub_mut() {
            overdub.keep_to(project);
        }
        let exists = |id: PatternId| project.pattern(id).is_some();
        self.next = self.next.filter(|&next| exists(next));
        if !exists(self.current) {
            let patterns = project.patterns();
            let there = patterns[at.min(patterns.len() - 1)].id;
            self.current = self.next.unwrap_or(there);
            self.reveal = Some(self.current);
        }
        if self.sounding_in_list().is_some_and(|id| !exists(id)) {
            // The one that sounds is the current one until it is deleted.
            self.replace_deleted(before);
            return;
        }
        let due = self.next.is_some();
        let current = self.current;
        let Some(deleted) = self.deleted() else {
            return;
        };
        if project.pattern(deleted.pattern.id) == Some(&deleted.pattern) {
            // An undo brought it back.
            let (id, replaced) = (deleted.pattern.id, deleted.replaced);
            self.current = id;
            if replaced {
                self.next = None;
            }
            if let Some(playing) = &mut self.playing {
                playing.deleted = None;
            }
        } else if !due {
            // The edit took the one due next away.
            deleted.replaced = true;
            self.next = Some(current);
        }
    }
}

/// `pattern`'s Bars and Time Signature as the list shows them, e.g. `2 BARS · 4/4`.
fn details(pattern: &Pattern) -> String {
    let bars = pattern.bars.get();
    let unit = if bars == 1 { "BAR" } else { "BARS" };
    format!("{bars} {unit} · {}", pattern.time_signature)
}

/// Pattern `index` of the list as messages name it, e.g. `Pattern 02`.
pub(crate) fn numbered(index: usize) -> String {
    format!("Pattern {:02}", index + 1)
}

/// The id of the PatternItem of `pattern`, the same wherever it is in the list.
fn item_id(PatternId(pattern): PatternId) -> egui::Id {
    egui::Id::unique(("pattern item", pattern))
}

impl App {
    /// The current Pattern, which the Play View shows and Play plays.
    pub(crate) fn current_pattern(&self) -> &Pattern {
        self.project
            .project()
            .pattern(self.patterns.current)
            .expect("the current Pattern is one of the Project after every edit")
    }

    /// The Pattern of the list whose pass sounds, alone or in the Song; `None` also when that
    /// one was deleted, and during the Count-in.
    pub(crate) fn sounding_in_list(&self) -> Option<PatternId> {
        if self.audio.count_in_time().is_some() {
            return None;
        }
        let alone = self.patterns.sounding_in_list();
        alone.or_else(|| self.song.sounding_in_list())
    }

    /// Where the current Pattern is in the list.
    pub(crate) fn current_pattern_index(&self) -> usize {
        self.pattern_index(self.patterns.current)
            .expect("the current Pattern is one of the Project after every edit")
    }

    pub(crate) fn pattern_index(&self, id: PatternId) -> Option<usize> {
        let mut patterns = self.project.project().patterns().iter();
        patterns.position(|pattern| pattern.id == id)
    }

    /// Follows the Patterns of the Project after an edit, an undo or a redo that may have
    /// added or removed some; `at` and `before` are what [`App::current_pattern_index`] and
    /// [`App::current_pattern`] were before.
    pub(crate) fn follow_project_patterns(&mut self, at: usize, before: Pattern) {
        self.patterns.keep_to(self.project.project(), at, before);
        self.play_patterns();
        self.follow_song();
    }

    /// Keeps the engine and the list in step: the queued Pattern becomes the current one when
    /// it starts, and the engine gets the one due next, or an edited one, for the next pass.
    /// Called every frame.
    pub(crate) fn play_patterns(&mut self) {
        if !self.audio.pattern_plays() {
            self.patterns.stop();
            return;
        }
        let project = self.project.project();
        if let Some(started) = self.audio.started() {
            self.patterns.pass_started(started);
            if started.heard {
                self.patterns.start_queued(started.number, project);
            }
        }
        if self.patterns.next.is_some() {
            // In the Chop View too, where nothing else may ask for a frame when it starts.
            self.egui_ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
        let due = self.patterns.due();
        let (Some(due), Some(playing)) = (project.pattern(due), &mut self.patterns.playing) else {
            return;
        };
        if let Some(position) = self.audio.rendered() {
            playing.overdub.pass_rendered(position.pass, project);
        }
        let due = playing.overdub.without_early_hits(due);
        let queued = playing.queued.last().map(|(_, pattern)| pattern);
        if *due != *queued.unwrap_or(&playing.sounding)
            && let Some(number) = self.audio.queue_pattern(engine_pattern(&due))
        {
            playing.queued.push((number, due.into_owned()));
        }
    }

    /// What the status bar says while a Pattern waits for the end of the pass or of the
    /// Count-in.
    pub(crate) fn next_pattern_message(&self) -> Option<String> {
        let number = numbered(self.pattern_index(self.patterns.next?)?);
        Some(if self.audio.count_in_time().is_some() {
            format!("{number} starts after the Count-in.")
        } else {
            format!("{number} starts at the end of this pass.")
        })
    }

    /// Makes the Pattern `id` current, or plays it from the end of the pass while another
    /// Pattern plays (M2-AC-14).
    fn choose_pattern(&mut self, id: PatternId) {
        self.status_message = None;
        self.patterns.choose(id);
        self.play_patterns();
    }

    /// Adds the Pattern of `edit`, New or Duplicate, after the last one, and makes it current
    /// unless a Pattern plays: that one goes on.
    fn add_pattern(&mut self, edit: Edit) {
        let Some(id) = self.project.project().next_pattern_id() else {
            self.say(format!(
                "The Pattern can't be added: {}.",
                EditError::NoPatternIdLeft
            ));
            return;
        };
        match self.edit(edit) {
            Ok(_) => {
                self.patterns.reveal = Some(id);
                if !self.audio.pattern_plays() {
                    self.choose_pattern(id);
                }
            }
            Err(EditError::TooManyPatterns) => {
                self.say(format!("A Project holds at most {MAX_PATTERNS} Patterns."));
            }
            Err(err) => self.say(format!("The Pattern can't be added: {err}.")),
        }
    }

    /// Deletes the current Pattern and its Song Entries as one undoable edit.
    fn delete_pattern(&mut self) {
        let id = self.patterns.current;
        let at = self.current_pattern_index();
        let before = self.current_pattern().clone();
        let song = self.project.project().song().iter();
        let entries = song.filter(|entry| entry.pattern == id).count();
        match self.edit(Edit::DeletePattern(id)) {
            Ok(_) => {
                self.follow_project_patterns(at, before);
                let with = match entries {
                    0 => String::new(),
                    1 => " with its 1 Song Entry".to_owned(),
                    _ => format!(" with its {entries} Song Entries"),
                };
                self.say(format!("{} deleted{with}. ⌘Z restores it.", numbered(at)));
            }
            Err(_) => {
                self.say("The last Pattern can't be deleted: a Project always has one.".to_owned());
            }
        }
    }

    /// Renames the Pattern `id` as one undoable edit, unless it has that name.
    fn rename_pattern(&mut self, id: PatternId, name: String) {
        let pattern = self.project.project().pattern(id);
        if pattern.is_some_and(|pattern| pattern.name != name) {
            self.edit(Edit::RenamePattern { pattern: id, name })
                .expect("the Pattern is in the list");
        }
    }

    /// Draws the Pattern list and does what the user asks of it.
    pub(crate) fn pattern_list(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let (space, text) = (&tokens.space, &tokens.text);
        let count = self.project.project().patterns().len();
        ui.horizontal(|ui| {
            ui.label(text.label.job("PATTERNS", kit.colors.text_4));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let count = format!("{count} / {MAX_PATTERNS}");
                ui.label(text.value_sm.job(&count, kit.colors.text_3));
            });
        });

        let sounding = self.sounding_in_list();
        let items: Vec<(PatternId, PatternItemState)> = self
            .project
            .project()
            .patterns()
            .iter()
            .enumerate()
            .map(|(index, pattern)| {
                let state = PatternItemState {
                    number: index + 1,
                    name: pattern.name.clone(),
                    details: details(pattern),
                    current: pattern.id == self.patterns.current,
                    playing: sounding == Some(pattern.id),
                    next: self.patterns.next == Some(pattern.id),
                };
                (pattern.id, state)
            })
            .collect();
        let reveal = self.patterns.reveal.take();
        let (mut chosen, mut renamed) = (None, None);
        // Room around the items for their focus rings, which the scroll area would cut.
        let ring = space.s1;
        let buttons = 2.0 * tokens.size.control_h + space.s1 + space.s2;
        let mut room = ui.available_rect_before_wrap();
        room.max.y -= buttons;
        // Not a scope: the rings' room is not part of the list's width.
        let mut scrolling = ui.new_child(egui::UiBuilder::new().max_rect(room.expand(ring)));
        let list = egui::ScrollArea::vertical()
            .id_salt("patterns")
            .content_margin(ring)
            .auto_shrink([false, true])
            .show(&mut scrolling, |ui| {
                ui.spacing_mut().item_spacing.y = space.s1;
                for (id, state) in &items {
                    let item = PatternItem::new(item_id(*id), state).show(ui);
                    if item.response.gained_focus() || reveal == Some(*id) {
                        let at_once = egui::style::ScrollAnimation::none();
                        item.response.scroll_to_me_animation(None, at_once);
                    }
                    if item.response.clicked() {
                        chosen = Some(*id);
                    }
                    if let Some(name) = item.renamed {
                        renamed = Some((*id, name));
                    }
                }
            });
        // `inner_rect` is as high as the room, also around a list that is shorter.
        let list_bottom = list.inner_rect.top() + list.content_size.y.min(list.inner_rect.height());

        let width = (room.width() - space.s1) / 2.0;
        let buttons = egui::Rect::from_min_size(
            egui::pos2(room.left(), list_bottom - ring + space.s2),
            egui::vec2(room.width(), buttons - space.s2),
        );
        let (mut new, mut duplicate, mut rename, mut delete) = (false, false, None, false);
        ui.scope_builder(egui::UiBuilder::new().max_rect(buttons), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(space.s1);
            let button = |ui: &mut egui::Ui, button: Button<'_>| ui.add(button.min_width(width));
            ui.horizontal(|ui| {
                new = button(ui, Button::new("NEW")).clicked();
                duplicate = button(ui, Button::new("DUPLICATE")).clicked();
            });
            ui.horizontal(|ui| {
                let response = button(ui, Button::new("RENAME"));
                rename = response.clicked().then(|| response.has_focus());
                delete = button(ui, Button::new("DELETE").danger()).clicked();
            });
        });

        // Before anything that changes which Pattern is current.
        if let Some((id, name)) = renamed {
            self.rename_pattern(id, name);
        }
        if let Some(from_key) = rename {
            let current = self.current_pattern();
            let (id, name) = (current.id, current.name.clone());
            PatternItem::begin_rename(ui.ctx(), item_id(id), &name, from_key);
            self.patterns.reveal = Some(id);
        }
        if delete {
            self.delete_pattern();
        }
        if duplicate {
            self.add_pattern(Edit::DuplicatePattern(self.patterns.current));
        }
        if new {
            self.add_pattern(Edit::CreatePattern);
        }
        if let Some(id) = chosen {
            self.choose_pattern(id);
        }
        if new || duplicate || delete || rename.is_some() || chosen.is_some() {
            // Drawn above as it was before.
            ui.ctx().request_repaint();
        }
    }
}
