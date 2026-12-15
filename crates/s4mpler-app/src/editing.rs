//! Edits of the open Project from the views: Pad Settings, Chops made, moved, deleted
//! and dragged, Tap Chopping, undo and redo, and keeping the engine in step with them.

use std::sync::Arc;

use s4mpler_project::{Applied, Chop, Edit, EditError, PadId, PadSettings, SourceFrames, SourceId};
use s4mpler_ui::{ChopEdge, EdgeDrag};

use crate::audio::PadCommand;
use crate::chop_view;
use crate::engine_mapping::{chop_audio, engine_pad, engine_settings};
use crate::pad_area::{self, ChopLook};
use crate::transport::first_source;
use crate::{App, SNAP_DISTANCE, Transport};

impl App {
    /// Applies `edit` to the Project as one undoable edit.
    pub(crate) fn edit(&mut self, edit: Edit) -> Result<Applied, EditError> {
        // Only a deleted Pattern takes entries away that the edit doesn't name.
        let song = match edit {
            Edit::DeletePattern(_) => self.project.project().song().to_vec(),
            _ => Vec::new(),
        };
        let applied = self.project.apply(edit.clone())?;
        self.song.follow_edit(&edit, &song, self.project.project());
        // It may tell of an edit that ⌘Z does not undo next any more.
        self.status_message = None;
        Ok(applied)
    }

    /// Makes the engine play `settings` on `pad` from its next buffer, without editing
    /// the Project. When its queue has no room for them, they wait for a later call, and
    /// this returns `false`.
    pub(crate) fn play_settings(&mut self, pad: PadId, settings: &PadSettings) -> bool {
        if self.engine_settings.get(&pad) == Some(settings) {
            return true;
        }
        let engine = engine_settings(settings);
        let sent = self
            .audio
            .send(PadCommand::SetSettings(engine_pad(pad), engine));
        if sent {
            self.engine_settings.insert(pad, *settings);
        }
        sent
    }

    /// Makes the engine play the Pad Settings that every Pad shows: the Project's, or the
    /// value of the Fader or Readout dragged on its Pad. Called after an edit, an undo or a
    /// redo, and by [`App::play_pad_changes_again`]. Once the queue is full, the rest wait
    /// with the Pad it had no room for, which logs it once.
    pub(crate) fn play_project_settings(&mut self) {
        for pad in PadId::all() {
            let settings = match self.draft {
                Some((dragged, settings)) if dragged == pad => settings,
                _ => self.project.project().pad(pad).settings,
            };
            if !self.play_settings(pad, &settings) {
                return;
            }
        }
    }

    /// Sends the engine the Pad Settings and the Chops that its queues had no room for when
    /// they changed, once they have. Called at the start of every frame and before each
    /// command of a Pad, so they go before the presses; it tries nothing while a queue is
    /// full, which would only log each frame.
    pub(crate) fn play_pad_changes_again(&mut self) {
        if self.audio.has_pad_room() {
            self.play_project_settings();
        }
        self.send_project_chops();
    }

    /// Sets the Pad Settings of `pad` as one undoable edit.
    pub(crate) fn edit_pad_settings(&mut self, pad: PadId, settings: PadSettings) {
        if self.project.project().pad(pad).settings == settings {
            return;
        }
        self.edit(Edit::SetPadSettings { pad, settings })
            .expect("every Pad takes Pad Settings");
        self.play_project_settings();
    }

    /// Makes the value of a Fader or a Readout dragged right now, if any, an edit.
    pub(crate) fn end_drags(&mut self) {
        if let Some((pad, settings)) = self.draft.take() {
            self.edit_pad_settings(pad, settings);
        }
        self.end_transport_drag();
        self.end_swing_drag();
        self.end_hit_drag();
    }

    /// Whether a drag goes on whose value an undo, a redo or another Project drops: that of a
    /// Fader, a Readout of the Play View or a Hit in the Grid.
    pub(crate) fn drags_dropped_by_commands(&self) -> bool {
        self.draft.is_some()
            || self.transport_draft.is_some()
            || self.swing_draft.is_some()
            || self.hit_draft.is_some()
    }

    /// Whether the Project would change if the drag that goes on, if any, ended now.
    pub(crate) fn drags_change_project(&self) -> bool {
        let project = self.project.project();
        self.draft
            .is_some_and(|(pad, settings)| project.pad(pad).settings != settings)
            || self.transport_drag_changes_project()
            || self.swing_draft.is_some_and(|(pattern, swing)| {
                let pattern = project.pattern(pattern);
                pattern.is_some_and(|pattern| pattern.swing != swing)
            })
            || self
                .hit_draft
                .is_some_and(|draft| self.hit_edit(draft).is_some())
    }

    /// Undoes the last edit, or redoes the last edit undone, and plays the result. When
    /// no Source is shown after it, the first Source of the Project is shown, if any.
    pub(crate) fn undo_or_redo(&mut self, redo: bool) {
        self.draft = None;
        self.transport_draft = None;
        self.swing_draft = None;
        self.hit_draft = None;
        self.drop_held_presses();
        let pattern_index = self.current_pattern_index();
        let pattern = self.current_pattern().clone();
        let edit = if redo {
            self.project.next_redo()
        } else {
            self.project.next_undo()
        };
        if let Some(edit) = edit {
            self.song.follow_history(edit, redo);
        }
        let changed = if redo {
            self.project.redo()
        } else {
            self.project.undo()
        };
        // Also with nothing to undo: the engine may play a Fader's dragged value.
        self.play_project_settings();
        if changed {
            self.play_project_chops();
            self.follow_project_patterns(pattern_index, pattern);
            // It may tell of the edit undone.
            self.status_message = None;
            let project = self.project.project();
            let shown = self.shown_source.filter(|&id| project.source(id).is_some());
            if shown.is_none() {
                self.show_source(first_source(project));
            }
        }
    }

    /// Gives the engine the audio of every Pad whose Chop changed since the engine last got
    /// one, and shows every Pad's Chop as the Project holds it, after an edit, an undo or a
    /// redo. Every Pad: the engine may still wait for the Chop a Pad showed before.
    pub(crate) fn play_project_chops(&mut self) {
        self.send_project_chops();
        self.show_pad_chops(|_| true);
    }

    /// Gives the engine the audio of every Pad whose Chop changed since the engine last got
    /// one, while its Chop queue has room; the others wait for a later call. A Chop whose
    /// Source has no audio stays silent.
    ///
    /// Each changed Chop is cut here from its Source's copy at the engine rate and
    /// swapped into the running engine without stopping audio (ADR-0005).
    fn send_project_chops(&mut self) {
        for pad in PadId::all() {
            let chop = self.project.project().pad(pad).chop;
            if self.engine_chops.get(&pad).copied() == chop {
                continue;
            }
            // Before the cut, which a full queue would throw away.
            if !self.audio.has_chop_room() {
                return;
            }
            let audio = chop.and_then(|chop| chop_audio(chop, &self.loaded));
            match chop {
                Some(chop) => self.engine_chops.insert(pad, chop),
                None => self.engine_chops.remove(&pad),
            };
            self.audio.set_chop(engine_pad(pad), audio);
        }
    }

    /// Shows on each Pad that `shown` accepts its Chop as the Project holds it: its
    /// length, its waveform from its Source's peaks, once they are built, and whether
    /// its Source is missing.
    pub(crate) fn show_pad_chops(&mut self, shown: impl Fn(PadId) -> bool) {
        let project = self.project.project();
        for pad in PadId::all().filter(|&pad| shown(pad)) {
            let look = project.pad(pad).chop.and_then(|chop| {
                let source = project.source(chop.source)?;
                let frames = chop.end.0.saturating_sub(chop.start.0);
                let waveform = self.loaded.get(&chop.source).and_then(|loaded| {
                    let peaks = loaded.peaks.as_ref()?;
                    Some(pad_area::waveform(peaks, &loaded.audio, chop))
                });
                Some(ChopLook {
                    seconds: frames as f64 / f64::from(source.sample_rate.max(1)),
                    waveform: waveform.unwrap_or_else(|| Arc::new([])),
                    source_missing: self.missing.contains_key(&chop.source),
                })
            });
            self.pad_area.set_chop(pad, look);
        }
    }

    /// `frame` of `source` moved to the nearest zero crossing within 5 ms while Snap is
    /// on (M1-AC-08); where it is when Snap is off or there is no crossing that near.
    pub(crate) fn snap(&self, source: SourceId, frame: SourceFrames) -> SourceFrames {
        let Some(loaded) = self.loaded.get(&source).filter(|_| self.snap) else {
            return frame;
        };
        let within = SNAP_DISTANCE.as_secs_f64() * f64::from(loaded.audio.sample_rate());
        loaded
            .audio
            .nearest_zero_crossing(frame, SourceFrames(within.round() as u64))
            .unwrap_or(frame)
    }

    /// The frames the Zoom shows: as last zoomed or scrolled, or framed anew on the
    /// selected Chop when the shown Source or the selected Pad changed.
    pub(crate) fn zoom_view(&mut self) -> Option<[SourceFrames; 2]> {
        let id = self.shown_source?;
        let project = self.project.project();
        let length = project.source(id)?.length;
        let pad = self.pad_area.selected();
        let chop = project.pad(pad).chop.filter(|chop| chop.source == id);
        let framed_on = (id, chop.map(|_| pad));
        match self.zoom {
            Some((on, view)) if on == framed_on => Some(view),
            _ => {
                let view = chop_view::framing(chop, length);
                self.zoom = Some((framed_on, view));
                Some(view)
            }
        }
    }

    /// Moves the selected Chop's edge with its tab: snapped, kept inside the Source and
    /// on its side of the other edge, shown while dragged, and one edit when dropped.
    pub(crate) fn drag_edge(&mut self, drag: EdgeDrag) {
        let pad = self.pad_area.selected();
        let project = self.project.project();
        let Some(chop) = project.pad(pad).chop else {
            return;
        };
        let Some(length) = project.source(chop.source).map(|source| source.length.0) else {
            return;
        };
        let frame = self.snap(chop.source, SourceFrames(drag.frame.0)).0;
        let moved = match drag.edge {
            ChopEdge::Start => Chop {
                start: SourceFrames(frame.min(chop.end.0 - 1)),
                ..chop
            },
            ChopEdge::End => Chop {
                end: SourceFrames(frame.clamp(chop.start.0 + 1, length)),
                ..chop
            },
        };
        if !drag.done {
            self.dragged_chop = Some((pad, moved));
            return;
        }
        self.dragged_chop = None;
        if moved != chop {
            self.edit(Edit::SetChopBoundaries {
                pad,
                start: moved.start,
                end: moved.end,
            })
            .expect("the moved edges lie inside the Source, start before end");
            self.play_project_chops();
        }
    }

    /// Return or Make Chop in the Chop View: turns the selected range of the shown Source,
    /// its edges snapped, into a Chop on the Pad the assignment rule gives, and selects
    /// that Pad. When all 64 Pads hold Chops, the Project stays unchanged and a message
    /// says why.
    pub(crate) fn make_chop(&mut self) {
        let (Some(source), Some([start, end])) = (self.shown_source, self.range) else {
            return;
        };
        if start >= end {
            return;
        }
        let snapped = [self.snap(source, start), self.snap(source, end)];
        // Two edges that snap onto one crossing keep where they were placed.
        let [start, end] = if snapped[0] < snapped[1] {
            snapped
        } else {
            [start, end]
        };
        if self.create_chop(Chop { source, start, end }) {
            self.range = None;
        }
    }

    /// Creates `chop` as one undoable edit on the Pad the assignment rule gives, selects
    /// that Pad, so the next Chop lands on the next empty Pad, and plays it. When all 64
    /// Pads hold Chops, the Project stays unchanged, a message says why, and this returns
    /// `false`.
    pub(crate) fn create_chop(&mut self, chop: Chop) -> bool {
        let (selected, bank) = (self.pad_area.selected(), self.pad_area.bank());
        let pad = self.project.project().pad_for_new_chop(selected, bank);
        match self.edit(Edit::CreateChop {
            chop,
            selected,
            bank,
        }) {
            Ok(_) => {
                self.chop_message = None;
                if let Some(pad) = pad {
                    self.pad_area.select(pad);
                }
                self.play_project_chops();
                true
            }
            Err(err) => {
                let message = format!("The Chop can't be made: {err}.");
                tracing::warn!("{message}");
                self.chop_message = Some(message);
                false
            }
        }
    }

    /// T or Tap Chop while the shown Source plays (M1-AC-09): ends the open Chop at the
    /// playhead and starts the next there; the first tap only starts one. Taps snap like
    /// manual boundaries.
    pub(crate) fn tap(&mut self) {
        let Some(source) = self
            .shown_source
            .filter(|_| self.transport == Transport::Playing)
        else {
            return;
        };
        self.end_tapped_chop(self.playhead);
        self.tap = Some((source, self.snap(source, self.playhead)));
    }

    /// Ends the open Chop of Tap Chopping at `end`, snapped, as a Chop of its own: one
    /// undoable edit. A Chop that would not end after it starts, as after the playhead was
    /// moved back, is not made.
    pub(crate) fn end_tapped_chop(&mut self, end: SourceFrames) {
        let Some((source, start)) = self.tap.take() else {
            return;
        };
        let end = self.snap(source, end);
        if start < end {
            self.create_chop(Chop { source, start, end });
        }
    }

    /// Moves the Chop and Pad Settings of `from` to `to`, or swaps the two Pads when `to`
    /// holds a Chop, as one undoable edit (M1-AC-31), and plays the result. The selection
    /// follows the Chop of `from`.
    pub(crate) fn move_pad(&mut self, from: PadId, to: PadId) {
        if from == to {
            return;
        }
        self.edit(Edit::MovePad { from, to })
            .expect("any two Pads can swap");
        if self.pad_area.selected() == from {
            self.pad_area.select(to);
        }
        self.draft = None;
        self.play_project_settings();
        self.play_project_chops();
    }

    /// Delete Chop in the Selected Chop panel: removes the Chop of `pad` as one undoable
    /// edit; the Pad keeps its Pad Settings.
    pub(crate) fn delete_chop(&mut self, pad: PadId) {
        if self.edit(Edit::DeleteChop { pad }).is_ok() {
            self.play_project_chops();
        }
    }
}
