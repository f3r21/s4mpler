//! Edits of the open Project from the views: Pad Settings, Chops made, moved, deleted
//! and dragged, Tap Chopping, undo and redo, and keeping the engine in step with them.

use s4mpler_project::{Chop, Edit, PadId, PadSettings, SourceFrames, SourceId};
use s4mpler_ui::{ChopEdge, EdgeDrag};

use crate::audio::PadCommand;
use crate::chop_view;
use crate::engine_mapping::{engine_pad, engine_settings};
use crate::{App, SNAP_DISTANCE, Transport};

impl App {
    /// Makes the engine play `settings` on `pad` from its next buffer, without editing
    /// the Project.
    pub(crate) fn play_settings(&mut self, pad: PadId, settings: &PadSettings) {
        let engine = engine_settings(settings);
        let id = engine_pad(pad);
        if self.pads[id].settings != engine {
            self.pads[id].settings = engine;
            self.audio.send(PadCommand::SetSettings(id, engine));
        }
    }

    /// Makes the engine play the Pad Settings of every Pad of the Project, after an
    /// edit, an undo or a redo.
    pub(crate) fn play_project_settings(&mut self) {
        for pad in PadId::all() {
            let settings = self.project.project().pad(pad).settings;
            self.play_settings(pad, &settings);
        }
    }

    /// Sets the Pad Settings of `pad` as one undoable edit.
    pub(crate) fn edit_pad_settings(&mut self, pad: PadId, settings: PadSettings) {
        if self.project.project().pad(pad).settings == settings {
            return;
        }
        self.project
            .apply(Edit::SetPadSettings { pad, settings })
            .expect("every Pad takes Pad Settings");
        self.play_project_settings();
    }

    /// Undoes the last edit, or redoes the last edit undone, and plays the result.
    pub(crate) fn undo_or_redo(&mut self, redo: bool) {
        self.draft = None;
        let changed = if redo {
            self.project.redo()
        } else {
            self.project.undo()
        };
        if changed {
            self.play_project_settings();
            self.play_project_chops();
        }
    }

    /// Gives the engine, and the Pads as they show, the audio of every Pad whose Chop
    /// changed since the engine last got one, after an edit, an undo or a redo. A Chop
    /// whose Source has no audio stays silent.
    ///
    /// Each changed Chop is cut from its Source here, converted and swapped into the
    /// running engine without stopping audio (ADR-0005); `self.pads` keeps it for the
    /// next audio restart.
    pub(crate) fn play_project_chops(&mut self) {
        for pad in PadId::all() {
            let chop = self.project.project().pad(pad).chop;
            if self.engine_chops.get(&pad).copied() == chop {
                continue;
            }
            let audio = chop.and_then(|chop| {
                let loaded = self.loaded.get(&chop.source)?;
                loaded.audio.stereo_range(chop.start.0, chop.end.0)
            });
            match chop {
                Some(chop) => self.engine_chops.insert(pad, chop),
                None => self.engine_chops.remove(&pad),
            };
            self.pad_area.set_chop(pad, audio.as_ref());
            self.audio.set_chop(engine_pad(pad), audio.as_ref());
            self.pads[engine_pad(pad)].chop = audio;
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
            .nearest_zero_crossing(frame.0, within.round() as u64)
            .map_or(frame, SourceFrames)
    }

    /// The frames the Zoom shows: as last zoomed or scrolled, or framed anew on the
    /// selected Chop when the shown Source or the selected Pad changed.
    pub(crate) fn zoom_view(&mut self) -> Option<[u64; 2]> {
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
        let frame = self.snap(chop.source, SourceFrames(drag.frame)).0;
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
            self.project
                .apply(Edit::SetChopBoundaries {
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
        match self.project.apply(Edit::CreateChop {
            chop,
            selected,
            bank,
        }) {
            Ok(()) => {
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
        self.project
            .apply(Edit::MovePad { from, to })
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
        if self.project.apply(Edit::DeleteChop { pad }).is_ok() {
            self.play_project_chops();
        }
    }
}
