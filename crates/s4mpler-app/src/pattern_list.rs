//! The Pattern list on the left of the Play View (`design/screens/m2/play-view.png`): which
//! Pattern is current, which plays and which comes next, and New, Duplicate, Rename and
//! Delete.

use eframe::egui;
use s4mpler_project::{Edit, EditError, MAX_PATTERNS, Pattern, PatternId, Project};
use s4mpler_ui::{Button, PatternItem, PatternItemState};

use crate::App;
use crate::engine_mapping::engine_pattern;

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
    /// The one that plays from the next pass on.
    queued: Option<Pattern>,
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

    /// The Pattern whose pass sounds, as the engine plays it; `None` while none plays.
    pub(crate) fn sounding(&self) -> Option<&Pattern> {
        self.playing.as_ref().map(|playing| &playing.sounding)
    }

    /// Plays `pattern`, the current one, from its start.
    pub(crate) fn start(&mut self, pattern: Pattern) {
        self.playing = Some(PlayingPattern {
            sounding: pattern,
            queued: None,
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
        match self.sounding() {
            Some(sounding) if sounding.id != id => self.next = Some(id),
            _ => {
                self.current = id;
                self.next = None;
            }
        }
    }

    /// The queued Pattern has started: it is the current one.
    fn start_queued(&mut self, project: &Project) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        let Some(started) = playing.queued.take() else {
            return;
        };
        if project.pattern(started.id).is_some() {
            self.current = started.id;
        }
        if self.next == Some(started.id) {
            self.next = None;
        }
        playing.sounding = started;
    }

    /// Keeps to the Patterns `project` has after an edit, an undo or a redo. `at` is where
    /// the current one was in the list: the one due next takes its place if it is gone, or
    /// else the one now there, or the last.
    fn keep_to(&mut self, project: &Project, at: usize) {
        let exists = |id: PatternId| project.pattern(id).is_some();
        self.next = self.next.filter(|&next| exists(next));
        if !exists(self.current) {
            let patterns = project.patterns();
            let there = patterns[at.min(patterns.len() - 1)].id;
            self.current = self.next.unwrap_or(there);
            self.reveal = Some(self.current);
        }
        let Some(sounding) = self.sounding().map(|sounding| sounding.id) else {
            return;
        };
        if sounding == self.current {
            return;
        }
        if exists(sounding) {
            // It is back, after an undo of its deletion.
            self.current = sounding;
            self.next = None;
        } else if self.next.is_none() {
            self.next = Some(self.current);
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
fn numbered(index: usize) -> String {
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

    /// Where the current Pattern is in the list.
    pub(crate) fn current_pattern_index(&self) -> usize {
        self.pattern_index(self.patterns.current)
            .expect("the current Pattern is one of the Project after every edit")
    }

    fn pattern_index(&self, id: PatternId) -> Option<usize> {
        let mut patterns = self.project.project().patterns().iter();
        patterns.position(|pattern| pattern.id == id)
    }

    /// Follows the Patterns of the Project after an edit, an undo or a redo that may have
    /// added or removed some; `at` is what [`App::current_pattern_index`] was before.
    pub(crate) fn follow_project_patterns(&mut self, at: usize) {
        self.patterns.keep_to(self.project.project(), at);
        self.play_patterns();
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
        if self.audio.queued_pattern_started() {
            self.patterns.start_queued(project);
        }
        let due = self.patterns.next.unwrap_or(self.patterns.current);
        let (Some(due), Some(playing)) = (project.pattern(due), &mut self.patterns.playing) else {
            return;
        };
        let sent = playing.queued.as_ref().unwrap_or(&playing.sounding);
        if due != sent && self.audio.queue_pattern(engine_pattern(due)) {
            playing.queued = Some(due.clone());
        }
    }

    /// What the status bar says while a Pattern waits for the end of the pass.
    pub(crate) fn next_pattern_message(&self) -> Option<String> {
        let index = self.pattern_index(self.patterns.next?)?;
        Some(format!(
            "{} starts at the end of this pass.",
            numbered(index)
        ))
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
        match self.project.apply(edit) {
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
        let song = self.project.project().song().iter();
        let entries = song.filter(|entry| entry.pattern == id).count();
        match self.project.apply(Edit::DeletePattern(id)) {
            Ok(_) => {
                self.follow_project_patterns(at);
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
            self.project
                .apply(Edit::RenamePattern { pattern: id, name })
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

        let sounding = self.patterns.sounding().map(|sounding| sounding.id);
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
        let list = ui
            .scope_builder(egui::UiBuilder::new().max_rect(room.expand(ring)), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("patterns")
                    .content_margin(ring)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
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
                    })
                    .inner_rect
            })
            .inner;

        let width = (room.width() - space.s1) / 2.0;
        let buttons = egui::Rect::from_min_size(
            egui::pos2(room.left(), list.bottom() - ring + space.s2),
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
