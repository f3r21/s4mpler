//! Overdub: the Pads pressed while it records become Hits of the Pattern that sounds, each one
//! undoable edit.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::iter;

use s4mpler_engine::{PressAction, PressReport};
use s4mpler_project::{
    PadId, PadPress, Pattern, PatternId, PatternTime, Quantize, Ticks, TriggerMode,
};

use crate::engine_mapping::project_pad;
use crate::{App, PLAYHEAD_REFRESH};

/// Overdub while a Pattern plays, from its start or its Count-in until it stops.
#[derive(Debug, Default)]
pub(crate) struct Overdub {
    /// Whether the presses from now on are recorded.
    recording: bool,
    /// The Gate Pads pressed while it recorded and not released yet.
    held: BTreeMap<PadId, RecordedPress>,
    /// The Hits the engine doesn't have yet.
    early: Vec<EarlyHit>,
}

/// A press to record, with the Quantize setting it was made with.
#[derive(Clone, Copy, Debug)]
struct RecordedPress {
    press: PressReport,
    quantize: Quantize,
}

/// A Hit at Step 0 whose press came just before the pass that starts there. The engine gets it
/// once that pass has started, or the Hit would sound right after its press.
#[derive(Clone, Copy, Debug)]
struct EarlyHit {
    pattern: PatternId,
    pad: PadId,
    /// The pass that has to start first.
    pass: u32,
}

impl Overdub {
    /// Forgets the Pads that are held: releasing them records nothing.
    pub(crate) fn drop_held(&mut self) {
        self.held.clear();
    }

    /// Follows the engine into `pass`: it gets the Hits that waited for that one.
    pub(crate) fn pass_rendered(&mut self, pass: u32) {
        self.early.retain(|early| pass < early.pass);
    }

    /// `pattern` as the engine should play it from the next pass on.
    pub(crate) fn without_early_hits<'a>(&self, pattern: &'a Pattern) -> Cow<'a, Pattern> {
        let mut pattern = Cow::Borrowed(pattern);
        for early in &self.early {
            if early.pattern == pattern.id {
                let hits = &mut pattern.to_mut().hits;
                hits.retain(|hit| (hit.tick, hit.pad) != (Ticks(0), early.pad));
            }
        }
        pattern
    }
}

impl RecordedPress {
    /// `time` in the pass `pass`, from the start of the pass of this press.
    fn time_since(&self, pass: u32, time: f64) -> PatternTime {
        let length = f64::from(self.press.pass_length.0);
        // The Count-in, pass 0, ends where the first pass starts.
        let start_of = |pass: u32| f64::from(pass.max(1)) * length;
        PatternTime(start_of(pass) - start_of(self.press.pass) + time)
    }
}

impl App {
    /// Whether Overdub is on, as it is from the start of its Count-in.
    pub(crate) fn overdub_on(&self) -> bool {
        self.patterns
            .overdub()
            .is_some_and(|overdub| overdub.recording)
    }

    /// Return in the Play View: starts or stops recording while a Pattern plays, which goes on.
    /// Otherwise it starts the Count-in of the current Pattern, also in place of the Song, and
    /// records.
    pub(crate) fn toggle_overdub(&mut self) {
        if !self.audio.pattern_plays() {
            self.start_pattern(true);
            self.follow_song();
        }
        if let Some(overdub) = self.patterns.overdub_mut() {
            overdub.recording = !overdub.recording;
        }
    }

    /// Records the Pads pressed and released since the last call. Called every frame, before
    /// any command: an undo then undoes a Hit played before it.
    pub(crate) fn follow_overdub(&mut self) {
        let presses: Vec<PressReport> = iter::from_fn(|| self.audio.next_press()).collect();
        // After the presses, so it knows of every pass they were in.
        if let Some(started) = self.audio.started() {
            self.patterns.pass_started(started);
        }
        for press in presses {
            self.follow_press(press);
        }
        let busy = |overdub: &Overdub| {
            overdub.recording || !overdub.held.is_empty() || !overdub.early.is_empty()
        };
        if self.patterns.overdub().is_some_and(busy) {
            // In the Chop View too, where nothing else may ask for a frame.
            self.egui_ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
    }

    fn follow_press(&mut self, press: PressReport) {
        let pad = project_pad(press.pad);
        let Some(overdub) = self.patterns.overdub_mut() else {
            return;
        };
        let recording = overdub.recording;
        // Released, or pressed again, by a click while its key is down.
        if let Some(held) = overdub.held.remove(&pad) {
            self.record_press(held, Some(held.time_since(press.pass, press.time.0)));
        }
        if press.action == PressAction::Released || !recording {
            return;
        }
        let pressed = RecordedPress {
            press,
            quantize: self.quantize,
        };
        match self.project.project().pad(pad).settings.trigger_mode {
            TriggerMode::OneShot => self.record_press(pressed, None),
            TriggerMode::Gate => {
                if let Some(overdub) = self.patterns.overdub_mut() {
                    overdub.held.insert(pad, pressed);
                }
            }
        }
    }

    /// Records the Gate Pads held right now as if they were released: what plays is about to
    /// stop, after which the engine doesn't say when they are.
    pub(crate) fn record_held_presses(&mut self) {
        let (Some(position), Some(overdub)) = (self.audio.rendered(), self.patterns.overdub_mut())
        else {
            return;
        };
        for held in std::mem::take(&mut overdub.held).into_values() {
            let released = held.time_since(position.pass, position.time.0);
            self.record_press(held, Some(released));
        }
    }

    /// Records a press as one undoable edit, with when a Gate Pad was released.
    fn record_press(&mut self, recorded: RecordedPress, released: Option<PatternTime>) {
        let RecordedPress { press, quantize } = recorded;
        let counting_in = self
            .audio
            .rendered()
            .is_none_or(|position| position.pass == 0);
        let pattern = if press.pass == 0 && counting_in {
            Some(self.patterns.due())
        } else {
            self.patterns.in_pass(press.pass.max(1))
        };
        let Some(pattern) = pattern else { return };
        let (pad, pressed) = (project_pad(press.pad), press.time.0);
        let pad_press = PadPress {
            pad,
            pressed: PatternTime(pressed),
            pass_length: Ticks(press.pass_length.0),
            released,
        };
        // Refused past the new end of a Pattern shortened during the pass, as the Hits there
        // were removed.
        let Ok(Some(hit)) = self.project.record_hit(pattern, pad_press, quantize) else {
            return;
        };
        // It may tell of an edit that ⌘Z does not undo next any more.
        self.status_message = None;
        // Moved forward to Step 0, not back to it.
        let early = pressed < 0.0 || pressed > f64::from(press.pass_length.0) / 2.0;
        if hit.tick == Ticks(0)
            && early
            && let Some(overdub) = self.patterns.overdub_mut()
        {
            overdub.early.push(EarlyHit {
                pattern,
                pad,
                pass: press.pass + 1,
            });
        }
    }
}
