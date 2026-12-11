//! The shown Source's playback in the Chop View: Space, the playhead, and the
//! engine-rate copies it plays from.

use std::sync::Arc;

use eframe::egui;
use s4mpler_engine::{FrameCount, SampleRate};
use s4mpler_project::{Project, SourceFrames, SourceId};

use crate::audio::SourcePlayback;
use crate::{App, PLAYHEAD_REFRESH, Transport};

/// The Source the Chop View shows when no other is chosen: the first of `project`.
pub(crate) fn first_source(project: &Project) -> Option<SourceId> {
    project.sources().first().map(|source| source.id)
}

impl App {
    /// Rebuilds the engine-rate copy of every Source not at `rate`, after the device
    /// rate changed.
    pub(crate) fn convert_sources_to(&mut self, rate: SampleRate) {
        for loaded in self.loaded.values_mut() {
            loaded.convert_to(rate);
        }
    }

    /// Shows `id` in the Chop View, or no Source when it is `None`, stopping the Source
    /// playing and putting the playhead at its start.
    pub(crate) fn show_source(&mut self, id: Option<SourceId>) {
        if self.shown_source != id {
            self.stop_source();
            self.transport = Transport::Stopped;
            self.playhead = SourceFrames(0);
            self.range = None;
            self.tap = None;
        }
        self.shown_source = id;
    }

    /// The shown Source's frame `position`, a frame of its copy at the engine rate.
    pub(crate) fn source_frame(&self, FrameCount(position): FrameCount) -> SourceFrames {
        let source_rate = self
            .shown_source
            .and_then(|id| self.project.project().source(id))
            .map_or(1, |source| u64::from(source.sample_rate));
        let engine_rate = u64::from(self.audio.sample_rate().hz());
        SourceFrames((position as u64 * source_rate + engine_rate / 2) / engine_rate.max(1))
    }

    /// Plays the shown Source from the playhead, or from its start when the playhead is
    /// at its end.
    pub(crate) fn play_source(&mut self) {
        let Some(id) = self.shown_source else { return };
        let (Some(source), Some(loaded)) =
            (self.project.project().source(id), self.loaded.get(&id))
        else {
            return;
        };
        if self.playhead.0 >= source.length.0 {
            self.playhead = SourceFrames(0);
        }
        let engine_rate = u64::from(self.audio.sample_rate().hz());
        let source_rate = u64::from(source.sample_rate).max(1);
        let from = (self.playhead.0 * engine_rate + source_rate / 2) / source_rate;
        let playback = Arc::clone(&loaded.playback);
        self.audio.play_source(playback, FrameCount(from as usize));
        self.transport = Transport::Playing;
    }

    /// Asks the engine to stop the Source; the playhead follows where it stopped.
    pub(crate) fn stop_source(&mut self) {
        if self.transport == Transport::Playing {
            self.audio.stop_source();
            self.transport = Transport::Stopping;
        }
    }

    /// Space in the Chop View: plays the shown Source, or stops it.
    pub(crate) fn toggle_source(&mut self) {
        match self.transport {
            Transport::Stopped => self.play_source(),
            Transport::Playing | Transport::Stopping => self.stop_source(),
        }
    }

    /// Moves the playhead with the Source while it plays, and to where it stopped.
    pub(crate) fn follow_playback(&mut self, ctx: &egui::Context) {
        if self.transport == Transport::Stopped {
            return;
        }
        match self.audio.source_playback() {
            SourcePlayback::Pending => {}
            SourcePlayback::Playing(position) => {
                // Extrapolated by the clock, it may run past the end before the stop
                // is reported.
                let length = self
                    .shown_source
                    .and_then(|id| self.project.project().source(id))
                    .map_or(SourceFrames(0), |source| source.length);
                self.playhead = self.source_frame(position).min(length);
            }
            SourcePlayback::Stopped(position) => {
                self.playhead = self.source_frame(position);
                self.transport = Transport::Stopped;
                // Stopping, or playing to the Source's end, ends the last tapped Chop.
                self.end_tapped_chop(self.playhead);
            }
        }
        if self.transport != Transport::Stopped {
            ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
    }
}
