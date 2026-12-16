//! Overdub: the Pads pressed while it records become Hits of the Pattern that sounds, each one
//! undoable edit.

use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};
use std::iter;

use s4mpler_engine::{PressAction, PressReport, TickCount};
use s4mpler_project::{
    PadId, PadPress, Pattern, PatternId, PatternTime, Project, Quantize, Ticks, TriggerMode,
};

use crate::audio::PadCommand;
use crate::engine_mapping::{engine_pad, project_pad};
use crate::{App, PLAYHEAD_REFRESH};

/// Overdub while a Pattern plays, from its start or its Count-in until it stops.
#[derive(Debug, Default)]
pub(crate) struct Overdub {
    /// Whether the presses from now on are recorded.
    recording: bool,
    /// The presses sent to the engine that it has not reported yet, oldest first.
    sent: Vec<SentPress>,
    /// The presses and releases the engine reported that the app has not followed yet, oldest
    /// first: those from a press in a pass whose Pattern the app doesn't know yet on.
    reported: VecDeque<Reported>,
    /// The Gate Pads pressed while it recorded and not released yet.
    held: BTreeMap<PadId, RecordedPress>,
    /// The Hits the engine doesn't have yet.
    early: Vec<EarlyHit>,
}

/// A press as the app sent it: what counts is how things were then, not when the engine
/// reports it.
#[derive(Clone, Copy, Debug)]
struct SentPress {
    pad: s4mpler_engine::PadId,
    /// Whether it is to be recorded.
    recording: bool,
    quantize: Quantize,
    trigger_mode: TriggerMode,
}

/// A press or a release as the engine reported it.
#[derive(Clone, Copy, Debug)]
enum Reported {
    Pressed(SentPress, PressReport),
    Released(PressReport),
}

/// A press to record, once its Pad is released if it is a Gate Pad.
#[derive(Clone, Copy, Debug)]
struct RecordedPress {
    press: PressReport,
    quantize: Quantize,
    /// The Pattern it sounded in.
    pattern: PatternId,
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
    /// Whether a press waits to become a Hit.
    pub(crate) fn has_unrecorded(&self) -> bool {
        let reported =
            |reported: &Reported| matches!(reported, Reported::Pressed(sent, _) if sent.recording);
        !self.held.is_empty()
            || self.sent.iter().any(|sent| sent.recording)
            || self.reported.iter().any(reported)
    }

    /// Takes the report of a press or a release, to follow after those before it. A press
    /// that was not sent while a Pattern played is left out.
    fn receive(&mut self, press: PressReport) {
        let reported = match press.action {
            PressAction::Released => Reported::Released(press),
            PressAction::Pressed => {
                let mut sent = self.sent.iter();
                let Some(index) = sent.position(|sent| sent.pad == press.pad) else {
                    return;
                };
                let sent = self.sent[index];
                // Reports come in the order of the presses: earlier ones have none.
                self.sent.drain(..=index);
                Reported::Pressed(sent, press)
            }
        };
        self.reported.push_back(reported);
    }

    /// Forgets the presses in Patterns that `project` has no more: a new one can get the id.
    pub(crate) fn keep_to(&mut self, project: &Project) {
        self.held
            .retain(|_, held| project.pattern(held.pattern).is_some());
    }

    /// Follows the engine into `pass`: it gets the Hits that waited for that one. Those that
    /// `project` has no more don't wait.
    pub(crate) fn pass_rendered(&mut self, pass: u32, project: &Project) {
        self.early.retain(|early| {
            let pattern = project.pattern(early.pattern);
            let exists = pattern.is_some_and(|pattern| {
                let mut hits = pattern.hits.iter();
                hits.any(|hit| (hit.tick, hit.pad) == (Ticks(0), early.pad))
            });
            pass < early.pass && exists
        });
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

    /// Sends the engine a command of the Pads the user plays.
    pub(crate) fn play_pad(&mut self, command: PadCommand) {
        // The device may have made room in the queues since the frame started.
        self.play_pad_changes_again();
        if !self.audio.send(command) {
            return;
        }
        if let PadCommand::Press(pad) = command
            && let Some(overdub) = self.patterns.overdub_mut()
        {
            let settings = self.project.project().pad(project_pad(pad)).settings;
            overdub.sent.push(SentPress {
                pad,
                recording: overdub.recording,
                quantize: self.quantize,
                trigger_mode: settings.trigger_mode,
            });
        }
    }

    /// Records the Pads pressed and released since the last call. Called every frame.
    pub(crate) fn follow_overdub(&mut self) {
        let presses: Vec<PressReport> = iter::from_fn(|| self.audio.next_press()).collect();
        // Read before `started`, which then tells of every pass up to that one (#158).
        let through = self.audio.started_through();
        let started = self.audio.started();
        if let Some(started) = started {
            self.patterns.pass_started(started);
        }
        // Only what `started` said is known.
        let known = through.filter(|_| started.is_some()).unwrap_or(0);
        if let Some(overdub) = self.patterns.overdub_mut() {
            for press in presses {
                overdub.receive(press);
            }
        }
        self.follow_reported(known);
        let busy = |overdub: &Overdub| {
            overdub.recording || overdub.has_unrecorded() || !overdub.early.is_empty()
        };
        if self.patterns.overdub().is_some_and(busy) {
            // In the Chop View too, where nothing else may ask for a frame.
            self.egui_ctx.request_repaint_after(PLAYHEAD_REFRESH);
        }
    }

    /// Follows the presses and releases reported, oldest first, up to a press in a pass after
    /// `known`, the last one whose Pattern the app knows: the engine reports a press at the
    /// first frame of a pass before what plays in that pass, and a Pattern queued after the
    /// press can still play it.
    fn follow_reported(&mut self, known: u32) {
        while let Some(overdub) = self.patterns.overdub_mut()
            && let Some(&reported) = overdub.reported.front()
        {
            if let Reported::Pressed(_, press) = reported
                && press.pass > known
            {
                return;
            }
            overdub.reported.pop_front();
            match reported {
                Reported::Pressed(sent, press) => self.follow_press(sent, press),
                Reported::Released(press) => self.release_held(project_pad(press.pad), &press),
            }
        }
    }

    /// Records `press`, at once or when it is released.
    fn follow_press(&mut self, sent: SentPress, press: PressReport) {
        let pad = project_pad(press.pad);
        // Pressed again while held, as by a click while its key is down.
        self.release_held(pad, &press);
        if !sent.recording {
            return;
        }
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
        let pressed = RecordedPress {
            press,
            quantize: sent.quantize,
            pattern,
        };
        match sent.trigger_mode {
            TriggerMode::OneShot => self.record_press(pressed, None),
            TriggerMode::Gate => {
                if let Some(overdub) = self.patterns.overdub_mut() {
                    overdub.held.insert(pad, pressed);
                }
            }
        }
    }

    /// Records the press of `pad` that is held, if any, as released when `at` says.
    fn release_held(&mut self, pad: PadId, at: &PressReport) {
        let overdub = self.patterns.overdub_mut();
        let Some(held) = overdub.and_then(|overdub| overdub.held.remove(&pad)) else {
            return;
        };
        let passes = self.patterns.ticks_between(held.press.pass, at.pass);
        self.record_press(held, Some(PatternTime(f64::from(passes.0) + at.time.0)));
    }

    /// The report of a press or a release of `pad` right now; `None` before playback started.
    fn report_now(&self, pad: s4mpler_engine::PadId, action: PressAction) -> Option<PressReport> {
        let position = self.audio.rendered()?;
        Some(PressReport {
            commands: 0,
            pad,
            action,
            time: position.time,
            pass: position.pass,
            pass_length: TickCount(self.patterns.pass_length(position.pass).0),
        })
    }

    /// Records the presses that the engine has not reported yet as if it did now, at most a
    /// buffer off: what comes next must not wait for it.
    fn settle_presses(&mut self) {
        self.follow_overdub();
        // Those that wait for the Pattern of their pass go to the one the app knows of.
        self.follow_reported(u32::MAX);
        let Some(overdub) = self.patterns.overdub_mut() else {
            return;
        };
        let unreported = overdub.sent.clone();
        for sent in &mut overdub.sent {
            // Its report may still come.
            sent.recording = false;
        }
        for sent in unreported.into_iter().filter(|sent| sent.recording) {
            if let Some(press) = self.report_now(sent.pad, PressAction::Pressed) {
                self.follow_press(sent, press);
            }
        }
    }

    /// Records every press made so far, the Gate Pads still held as if they were released:
    /// after what plays stops, the engine doesn't say when they are.
    pub(crate) fn record_held_presses(&mut self) {
        self.settle_presses();
        let held = self.patterns.overdub().map(|overdub| &overdub.held);
        let held: Vec<_> = held.into_iter().flatten().map(|(&pad, _)| pad).collect();
        for pad in held {
            if let Some(now) = self.report_now(engine_pad(pad), PressAction::Released) {
                self.release_held(pad, &now);
            }
        }
    }

    /// Forgets the Gate Pads that are held, before an undo or a redo: releasing them would
    /// record a Hit in place of what can be redone. Pads already played are recorded first.
    pub(crate) fn drop_held_presses(&mut self) {
        self.settle_presses();
        if let Some(overdub) = self.patterns.overdub_mut() {
            overdub.held.clear();
        }
    }

    /// Records a press as one undoable edit, with when a Gate Pad was released.
    fn record_press(&mut self, recorded: RecordedPress, released: Option<PatternTime>) {
        let RecordedPress {
            press,
            quantize,
            pattern,
        } = recorded;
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
