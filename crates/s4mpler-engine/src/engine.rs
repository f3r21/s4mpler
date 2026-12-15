//! The real-time engine: 64 Pads, the Voices they start, the Pattern or the Song that plays
//! them and the Metronome.

use std::sync::Arc;
use std::time::Duration;

use crate::{
    EngineMonitor, Filter, FilterType, FrameCount, Hit, Metronome, OutputFrame, PAD_COUNT, PadId,
    PadSettings, Pads, Pattern, PlaybackPosition, PlaybackReport, PlaybackStage, PressAction,
    PressReport, ProjectTempo, SampleRate, Song, SongProgress, StereoBuffer, TickCount,
    TriggerMode, Velocity, VoiceMode,
    audio::gain,
    handover::Handover,
    metronome::ClickPlayer,
    pattern::{FineTicks, PatternPosition},
    report::Reports,
    song::SongPosition,
};

/// At most this many Voices sound at once, besides stolen Voices in their 2 ms fade.
pub const MAX_VOICES: usize = 64;
/// How long a stopped Voice takes to fade out: by Mono restart, a Choke Group, a
/// stop-Pad event or Voice stealing.
const STOP_FADE: Duration = Duration::from_millis(2);
/// Replaced Chops the engine can keep while Voices fade out with them: one per Voice,
/// stolen ones included, so it never runs out while they are handed back.
const REPLACED_CHOPS: usize = 2 * MAX_VOICES;
/// How long the end of a looping Chop crosses into its start.
const LOOP_CROSSFADE: Duration = Duration::from_millis(10);

/// Why an [`Engine`] can't be built.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// A Chop must be converted to the engine rate before the engine gets it.
    #[error("the Chop of Pad {pad} is at {chop} Hz but the engine runs at {engine} Hz")]
    SampleRateMismatch { pad: PadId, chop: u32, engine: u32 },
}

/// What a Voice is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Playing at full level.
    Sounding,
    /// Falling to silence after a Gate Pad was released, or the Hit that started the
    /// Voice ended or was stopped.
    Release,
    /// Fading out over [`STOP_FADE`] because it was stopped.
    Stopping,
}

/// Where a Voice reads its Chop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChopSlot {
    /// The Chop its Pad holds.
    Pad,
    /// A Chop its Pad held before, kept at this index of `Engine::replaced` while the
    /// Voice fades out.
    Replaced(usize),
}

/// One sounding instance of a Pad's Chop.
#[derive(Clone, Copy, Debug)]
struct Voice {
    pad: PadId,
    chop: ChopSlot,
    /// When the Voice started, in Voices started by the engine: lower is older.
    started: u64,
    /// Where the Hit that started the Voice ends, from the start of the current pass;
    /// `None` when a key or a click started it.
    hit_end: Option<PatternPosition>,
    /// Frames the Voice has played so far.
    played: usize,
    /// Chop frames per played frame, from tune.
    rate: f64,
    /// Frames from silence to full level at the start.
    attack: usize,
    stage: Stage,
    /// The fall to silence the Voice is in, if any.
    fade: Option<Fade>,
    /// The gain of the left and right channel, from volume, pan and velocity.
    gains: [f32; 2],
    /// Whether the Voice plays its Chop from the end.
    reverse: bool,
    /// For a looping Voice, the output frames over which the end of each pass crosses
    /// into the start of the next; `None` when the Voice plays the Chop once.
    loop_crossfade: Option<usize>,
    /// The Voice's own filter, if the Pad has one.
    filter: Option<StateVariableFilter>,
}

/// A 12 dB/oct state-variable filter discretised by the topology-preserving
/// transform (trapezoidal integrators, cutoff prewarped), one state per channel.
#[derive(Clone, Copy, Debug)]
struct StateVariableFilter {
    high_pass: bool,
    /// 1 / Q.
    damping: f64,
    /// Coefficients from the cutoff and the damping.
    a1: f64,
    a2: f64,
    a3: f64,
    /// The two integrators' states of the left and right channel.
    states: [[f64; 2]; 2],
}

impl StateVariableFilter {
    /// The filter `filter` describes at `sample_rate`, or `None` when it is off.
    fn new(filter: &Filter, sample_rate: SampleRate) -> Option<Self> {
        let high_pass = match filter.filter_type {
            FilterType::Off => return None,
            FilterType::LowPass => false,
            FilterType::HighPass => true,
        };
        let rate = f64::from(sample_rate.hz());
        // Below Nyquist, or the prewarped cutoff turns negative and the filter blows up.
        let cutoff = f64::from(filter.cutoff).clamp(20.0, 0.49 * rate);
        // Resonance 0 to 100 % maps linearly to Q from 1/√2 (Butterworth) to 10.
        let butterworth = std::f64::consts::FRAC_1_SQRT_2;
        let q = butterworth
            + (10.0 - butterworth) * f64::from(filter.resonance).clamp(0.0, 100.0) / 100.0;
        let g = (std::f64::consts::PI * cutoff / rate).tan();
        let damping = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + damping));
        Some(Self {
            high_pass,
            damping,
            a1,
            a2: g * a1,
            a3: g * g * a1,
            states: [[0.0; 2]; 2],
        })
    }

    /// Filters the next frame.
    fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0; 2];
        for ((input, state), out) in frame.into_iter().zip(&mut self.states).zip(&mut out) {
            let input = f64::from(input);
            let [ic1, ic2] = *state;
            let v3 = input - ic2;
            let band = self.a1 * ic1 + self.a2 * v3;
            let low = ic2 + self.a2 * ic1 + self.a3 * v3;
            *state = [2.0 * band - ic1, 2.0 * low - ic2];
            let filtered = if self.high_pass {
                input - self.damping * band - low
            } else {
                low
            };
            *out = filtered as f32;
        }
        out
    }
}

/// A linear fall from a level to silence.
#[derive(Clone, Copy, Debug)]
struct Fade {
    from: f32,
    /// Frames from `from` to silence.
    length: usize,
    /// Frames of the fall played so far.
    elapsed: usize,
}

impl Fade {
    /// The level of the next frame; silence once the fall is over.
    fn gain(self) -> f32 {
        let remaining = self.length.saturating_sub(self.elapsed);
        self.from * remaining as f32 / self.length.max(1) as f32
    }
}

impl Voice {
    /// A Voice of `pad` with its Pad Settings, started at `velocity` and played at
    /// `sample_rate`.
    fn new(
        pad: PadId,
        velocity: Velocity,
        started: u64,
        hit_end: Option<PatternPosition>,
        settings: &PadSettings,
        sample_rate: SampleRate,
    ) -> Self {
        let volume = gain(settings.volume);
        let pan = f32::from(settings.pan.clamp(-100, 100)) / 100.0;
        let balance = [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)];
        // The spec's rate also has the Source-to-engine rate ratio, but the Chop is
        // already at the engine rate (`Engine::new` checks it), so that ratio is 1.
        let octaves = f64::from(settings.semitones) / 12.0 + f64::from(settings.cents) / 1200.0;
        Self {
            pad,
            chop: ChopSlot::Pad,
            started,
            hit_end,
            played: 0,
            rate: octaves.exp2(),
            attack: frames_in(settings.attack, sample_rate),
            stage: Stage::Sounding,
            fade: None,
            gains: balance.map(|gain| gain * volume * velocity.gain()),
            reverse: settings.reverse,
            loop_crossfade: settings
                .looping
                .then(|| frames_in(LOOP_CROSSFADE, sample_rate)),
            filter: StateVariableFilter::new(&settings.filter, sample_rate),
        }
    }

    /// The next frame of `chop` the Voice plays, or `None` once the Chop is over.
    fn next_frame(&self, chop: &[[f32; 2]]) -> Option<[f32; 2]> {
        // From the played frame count, not by adding up `rate`, so no error builds up.
        let position = self.played as f64 * self.rate;
        let length = chop.len() as f64;
        let Some(crossfade) = self.loop_crossfade.filter(|_| !chop.is_empty()) else {
            return (position < length).then(|| read(chop, self.reverse, position));
        };
        // Every pass plays the whole Chop, from its start to its end. The last 10 ms of
        // output of a pass overlap the first 10 ms of the next: the two cross with equal
        // power, so the next pass starts that much before this one ends, and passes
        // start `period` Chop frames apart. In Chop frames the crossfade scales with
        // the rate, so it lasts 10 ms of output at any tune.
        let crossfade = (crossfade as f64 * self.rate).min(length / 2.0);
        let period = length - crossfade;
        let position = if position < crossfade {
            position
        } else {
            crossfade + (position - crossfade) % period
        };
        let tail = read(chop, self.reverse, position);
        if position < period {
            return Some(tail);
        }
        // Equal power: the two gains' squares sum to 1 throughout.
        let angle = (position - period) / crossfade * std::f64::consts::FRAC_PI_2;
        let (fade_out, fade_in) = (angle.cos() as f32, angle.sin() as f32);
        let head = read(chop, self.reverse, position - period);
        Some([0, 1].map(|channel| tail[channel] * fade_out + head[channel] * fade_in))
    }

    /// The level of the next frame, from 0 to 1: rising through the attack, then
    /// full, until a fade takes over from the level reached.
    fn gain(&self) -> f32 {
        self.fade.map_or_else(
            || {
                if self.played >= self.attack {
                    1.0
                } else {
                    self.played as f32 / self.attack as f32
                }
            },
            Fade::gain,
        )
    }

    /// Whether a Hit started the Voice, not a key or a click.
    fn started_by_hit(&self) -> bool {
        self.hit_end.is_some()
    }

    /// The frames until the end of its Hit releases the Voice, if it does.
    ///
    /// The Pattern is at `position` and plays at `tempo`; `mode` is the Trigger Mode of the
    /// Voice's Pad. `None` when a key or a click started the Voice, its Pad is One-shot, or
    /// it is already falling to silence.
    fn frames_until_hit_end(
        &self,
        mode: TriggerMode,
        position: PatternPosition,
        tempo: ProjectTempo,
    ) -> Option<u64> {
        let end = self.hit_end?;
        (mode == TriggerMode::Gate && self.stage == Stage::Sounding)
            .then(|| position.frames_until(end, tempo))
    }

    /// Makes the Voice fall linearly from its level to silence over `frames` frames,
    /// or ends it at once when `frames` is zero.
    fn fade_out(&mut self, frames: usize) {
        self.fade = Some(Fade {
            from: self.gain(),
            length: frames,
            elapsed: 0,
        });
    }

    /// Makes the Voice fade out over `frames` frames, unless it already is stopping.
    fn stop(&mut self, frames: usize) {
        if self.stage != Stage::Stopping {
            self.stage = Stage::Stopping;
            self.fade_out(frames);
        }
    }
}

/// The frame of `chop` at `position`, in Chop frames from its start, or from its end
/// when `reverse`d, interpolated between frames. Outside the Chop is silence.
fn read(chop: &[[f32; 2]], reverse: bool, position: f64) -> [f32; 2] {
    let index = position.floor();
    let fraction = (position - index) as f32;
    let at = |offset: f64| {
        let frame = index + offset;
        if frame < 0.0 || frame >= chop.len() as f64 {
            return [0.0, 0.0];
        }
        let frame = frame as usize;
        chop[if reverse {
            chop.len() - 1 - frame
        } else {
            frame
        }]
    };
    let (before, current, next, after) = (at(-1.0), at(0.0), at(1.0), at(2.0));
    [0, 1].map(|channel| {
        hermite(
            [
                before[channel],
                current[channel],
                next[channel],
                after[channel],
            ],
            fraction,
        )
    })
}

/// 4-point, 3rd-order Hermite interpolation of four neighbouring samples, at
/// `fraction` of the way from the second to the third.
fn hermite([before, current, next, after]: [f32; 4], fraction: f32) -> f32 {
    let c1 = 0.5 * (next - before);
    let c2 = before - 2.5 * current + 2.0 * next - 0.5 * after;
    let c3 = 0.5 * (after - before) + 1.5 * (current - next);
    ((c3 * fraction + c2) * fraction + c1) * fraction + current
}

/// The shown Source as the Chop View plays it, from a playhead.
#[derive(Debug)]
struct SourcePlayer {
    /// The Source at the engine rate. The UI keeps its own reference, so dropping this
    /// one never frees the audio.
    audio: Arc<StereoBuffer>,
    /// The next frame to play.
    position: usize,
    playing: bool,
}

/// What playback plays.
#[derive(Clone, Copy, Debug)]
enum Playing {
    /// `Engine::pattern`, in a loop.
    Pattern,
    /// `Engine::song`, once, at this position.
    Song(SongPosition),
}

/// One pass of a Pattern, or the Count-in, as presses in it are measured.
#[derive(Clone, Copy, Debug)]
struct Pass {
    /// Counted from 1 since playback started; 0 for the Count-in.
    number: u32,
    /// Where it starts, from the start of the first pass; for the Count-in, the start of the
    /// first pass.
    start: PatternPosition,
    /// The length of its Pattern or, for the Count-in, of the one due to play first.
    length: TickCount,
}

/// How far playback is in the current pass of a Pattern, in a loop or in the Song.
#[derive(Debug)]
struct Playback {
    playing: Playing,
    tempo: ProjectTempo,
    /// Whether the Count-in plays, not a pass yet. It lasts until position zero.
    counting_in: bool,
    /// Which pass plays, counted from 1; 0 during the Count-in.
    pass: u32,
    /// Where the current pass starts, from the start of the first one.
    pass_start: PatternPosition,
    /// The position of the next frame to render, from the start of the current pass.
    /// Negative during a Count-in, and when the pass starts less than half a frame after
    /// that frame.
    position: PatternPosition,
    /// The index of the next Hit to start in the current pass.
    next: usize,
    /// The next beat the Metronome clicks on, from the start of the current pass; the end of
    /// the pass, or of the Count-in, after its last beat. Negative during a Count-in.
    next_beat: FineTicks,
}

impl Playback {
    /// Where the current pass of `pattern`, or the Count-in, ends.
    fn end(&self, pattern: &Pattern) -> FineTicks {
        if self.counting_in {
            FineTicks::ZERO
        } else {
            pattern.length()
        }
    }

    /// The next Hit of the current pass of `pattern` to start: none after its last one, nor
    /// during the Count-in.
    fn next_hit<'a>(&self, pattern: &'a Pattern) -> Option<&'a Hit> {
        pattern.hits().get(self.next).filter(|_| !self.counting_in)
    }

    /// The frames left until the next Hit of the current pass of `pattern` starts or, after
    /// its last Hit or during the Count-in, until the pass or the Count-in ends.
    fn wait(&self, pattern: &Pattern, sample_rate: SampleRate) -> u64 {
        let next = self
            .next_hit(pattern)
            .map_or(self.end(pattern), |hit| pattern.start_of(hit));
        let target = PatternPosition::new(next, sample_rate);
        self.position.frames_until(target, self.tempo)
    }

    /// The frames left until the next beat of the current pass of `pattern` or the
    /// Count-in, or `None` after its last one.
    fn wait_for_beat(&self, pattern: &Pattern, sample_rate: SampleRate) -> Option<u64> {
        (self.next_beat < self.end(pattern)).then(|| {
            let target = PatternPosition::new(self.next_beat, sample_rate);
            self.position.frames_until(target, self.tempo)
        })
    }

    /// Goes on to the next pass, the first one after a Count-in, at the end of the one of
    /// `pattern`. Returns where it starts, from the start of the pass that ends.
    fn start_next_pass(&mut self, pattern: &Pattern, sample_rate: SampleRate) -> PatternPosition {
        // From the exact end of the pass, not from the frame nearest to it, so no error
        // builds up.
        let end = PatternPosition::new(self.end(pattern), sample_rate);
        self.position = self.position.since(end);
        self.counting_in = false;
        self.pass += 1;
        self.pass_start = self.pass_start + end;
        self.next = 0;
        self.next_beat = FineTicks::ZERO;
        end
    }
}

/// Plays the 64 Pads, a Pattern or the Song, and the shown Source. Lives on the audio thread
/// once built.
///
/// Every method but [`Engine::new`] and [`Engine::monitor`] runs on the audio thread and
/// never allocates, frees, locks or blocks (ADR-0005).
#[derive(Debug)]
pub struct Engine {
    sample_rate: SampleRate,
    pads: Pads,
    /// Free slots are `None`; the order of slots means nothing.
    voices: [Option<Voice>; MAX_VOICES],
    /// Voices stolen to make room, fading out over [`STOP_FADE`] outside the limit of
    /// [`MAX_VOICES`]. Free slots are `None`.
    stolen: [Option<Voice>; MAX_VOICES],
    /// Chops replaced while Voices played them, kept until those Voices have faded
    /// out and [`Engine::released_chop`] hands them back. Free slots are `None`.
    replaced: [Option<StereoBuffer>; REPLACED_CHOPS],
    /// Voices started so far.
    started: u64,
    /// The Source last played, if any.
    source: Option<SourcePlayer>,
    /// The Pattern last played, if any.
    pattern: Option<Handover<Pattern>>,
    /// The Song last played, if any.
    song: Option<Handover<Song>>,
    /// `None` while neither plays.
    playback: Option<Playback>,
    /// Whether the Song ended by itself and neither it nor a Pattern was played since.
    song_ended: bool,
    clicks: ClickPlayer,
    /// The pass each Pad was last pressed in, until its release or the next start of playback.
    pressed_in: [Option<Pass>; PAD_COUNT],
    /// Frames rendered so far.
    rendered: u64,
    /// Playback commands applied so far, wrapping ([`PlaybackReport::commands`]).
    commands: u32,
    /// Where every [`EngineMonitor`] reads what the engine reports.
    reports: Arc<Reports>,
}

impl Engine {
    /// An engine running at `sample_rate` playing `pads`, whose Chops must be at that
    /// rate.
    pub fn new(sample_rate: SampleRate, pads: Pads) -> Result<Self, EngineError> {
        for (pad, content) in pads.iter() {
            if let Some(chop) = &content.chop
                && chop.sample_rate() != sample_rate
            {
                return Err(EngineError::SampleRateMismatch {
                    pad,
                    chop: chop.sample_rate().hz(),
                    engine: sample_rate.hz(),
                });
            }
        }
        Ok(Self {
            sample_rate,
            pads,
            voices: [None; MAX_VOICES],
            stolen: [None; MAX_VOICES],
            replaced: std::array::from_fn(|_| None),
            started: 0,
            source: None,
            pattern: None,
            song: None,
            playback: None,
            song_ended: false,
            clicks: ClickPlayer::new(sample_rate),
            pressed_in: [None; PAD_COUNT],
            rendered: 0,
            commands: 0,
            reports: Arc::default(),
        })
    }

    /// Reads what the engine reports from now on, from another thread. Get it before the
    /// engine goes to the audio thread.
    #[must_use]
    pub fn monitor(&self) -> EngineMonitor {
        EngineMonitor::new(Arc::clone(&self.reports))
    }

    /// Starts a Voice of `pad` at the next frame [`Engine::process`] renders, at
    /// (`velocity` / 127)² times the Pad's gain. A Pad without a Chop stays silent. When
    /// [`MAX_VOICES`] already sound, the oldest Voice in release or fading out or, if
    /// none is, the oldest Voice makes room: it fades out over 2 ms beside the others.
    ///
    /// While a Pattern or its Count-in plays, [`EngineMonitor::next_press`] tells when.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn press_pad(&mut self, pad: PadId, velocity: Velocity) {
        real_time(|| {
            self.report_press(pad, PressAction::Pressed);
            self.start_voice(pad, velocity, None);
        });
    }

    /// Starts the release stage of the sounding Voices that [`Engine::press_pad`] started
    /// of `pad` if it is a Gate Pad. Releasing a One-shot Pad has no effect on its Voices.
    ///
    /// While a Pattern or its Count-in plays, [`EngineMonitor::next_press`] tells when.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn release_pad(&mut self, pad: PadId) {
        real_time(|| {
            self.report_press(pad, PressAction::Released);
            self.release_voices(|voice, mode| {
                voice.pad == pad && !voice.started_by_hit() && mode == TriggerMode::Gate
            });
        });
    }

    /// Fades out every Voice of `pad` within 2 ms.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn stop_pad(&mut self, pad: PadId) {
        real_time(|| self.stop_voices(|voice, _| voice == pad));
    }

    /// Plays `source`, which must be at the engine rate, from frame `from`, alongside
    /// the Pads, until its end or [`Engine::stop_source`]. Returns the Source played
    /// before, if any: the caller drops it, off the audio thread if it may be the last
    /// reference (ADR-0005).
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn play_source(
        &mut self,
        source: Arc<StereoBuffer>,
        from: FrameCount,
    ) -> Option<Arc<StereoBuffer>> {
        real_time(|| {
            let player = SourcePlayer {
                position: from.0.min(source.frames().len()),
                audio: source,
                playing: true,
            };
            self.source.replace(player).map(|old| old.audio)
        })
    }

    /// Stops the Source at the frame it reached.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn stop_source(&mut self) {
        real_time(|| {
            if let Some(player) = &mut self.source {
                player.playing = false;
            }
        });
    }

    /// Whether the Source plays, and the next frame of it to play: where it stopped
    /// when it doesn't. `None` before any Source played.
    #[must_use]
    pub fn source_position(&self) -> Option<(bool, FrameCount)> {
        self.source
            .as_ref()
            .map(|player| (player.playing, FrameCount(player.position)))
    }

    /// Gives `pad` the Pad Settings `settings`. Voices started from now on play with
    /// them, and releasing the Pad follows its new Trigger Mode and release; Voices
    /// already sounding keep the volume, pan, tune, attack, filter, reverse and loop
    /// they started with.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn set_pad_settings(&mut self, pad: PadId, settings: PadSettings) {
        real_time(|| self.pads[pad].settings = settings);
    }

    /// Gives `pad` the Chop `chop`, which must be at the engine rate, or takes its Chop
    /// away with `None`. Voices started from now on play `chop`; the Pad's sounding
    /// Voices fade out over 2 ms with the Chop they started with, which the engine
    /// keeps until then and hands back through [`Engine::released_chop`].
    ///
    /// Returns the Chop to drop now: the old one when no Voice plays it, or `chop`
    /// itself, unchanged, when it is not at the engine rate. The caller drops it off
    /// the audio thread (ADR-0005).
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn set_chop(&mut self, pad: PadId, chop: Option<StereoBuffer>) -> Option<StereoBuffer> {
        real_time(|| {
            if chop
                .as_ref()
                .is_some_and(|chop| chop.sample_rate() != self.sample_rate)
            {
                return chop;
            }
            let old = std::mem::replace(&mut self.pads[pad].chop, chop);
            let plays_old = |voice: &Voice| voice.pad == pad && voice.chop == ChopSlot::Pad;
            if !self
                .voices
                .iter()
                .chain(&self.stolen)
                .flatten()
                .any(plays_old)
            {
                return old;
            }
            let Some(slot) = self.replaced.iter().position(Option::is_none) else {
                // Not reached while the caller takes the released Chops back: there is
                // a slot per Voice. Otherwise the Voices end at once.
                for slot in self.voices.iter_mut().chain(&mut self.stolen) {
                    if slot.as_ref().is_some_and(plays_old) {
                        *slot = None;
                    }
                }
                return old;
            };
            let frames = self.frames_in(STOP_FADE).max(1);
            for voice in self.voices.iter_mut().chain(&mut self.stolen).flatten() {
                if plays_old(voice) {
                    voice.chop = ChopSlot::Replaced(slot);
                    voice.stop(frames);
                }
            }
            self.replaced[slot] = old;
            None
        })
    }

    /// A Chop that [`Engine::set_chop`] replaced and whose Voices have all faded out,
    /// if any; call it until it returns `None`. The caller drops it off the audio
    /// thread (ADR-0005).
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn released_chop(&mut self) -> Option<StereoBuffer> {
        real_time(|| {
            let mut in_use = [false; REPLACED_CHOPS];
            for voice in self.voices.iter().chain(&self.stolen).flatten() {
                if let ChopSlot::Replaced(slot) = voice.chop {
                    in_use[slot] = true;
                }
            }
            self.replaced
                .iter_mut()
                .zip(in_use)
                .find_map(|(chop, in_use)| if in_use { None } else { chop.take() })
        })
    }

    /// Plays `pattern` in a loop at `tempo`, from its start at the next frame
    /// [`Engine::process`] renders. Each Hit plays its Pad as [`Engine::press_pad`] does,
    /// at the frame of its tick, or later by the Pattern's Swing; Hits at the same frame
    /// start in Pad order, after the presses at that frame. On a Gate Pad, a Hit's Voice
    /// enters release when the Hit's length has passed.
    ///
    /// What played before stops first, as [`Engine::stop_playback`] does: Voices that still
    /// play out after the end of the Song enter release too. Returns the Pattern played
    /// before, if any: the caller drops it off the audio thread (ADR-0005). The engine keeps
    /// the Song played before until [`Engine::play_song`] returns it. What was queued won't
    /// play and comes back through [`Engine::released_pattern`] or [`Engine::released_song`].
    #[must_use = "the Pattern played before must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn play_pattern(&mut self, pattern: Pattern, tempo: ProjectTempo) -> Option<Pattern> {
        real_time(|| self.start_pattern(pattern, tempo, FineTicks::ZERO))
    }

    /// [`Engine::play_pattern`] after a Count-in: one bar of Metronome in the Time Signature
    /// of `pattern`, audible even while the Metronome is off, then `pattern` from its start.
    /// A Pattern queued during the Count-in plays in place of `pattern` once the Count-in,
    /// which keeps the Time Signature it started in, is over.
    #[must_use = "the Pattern played before must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn count_in_pattern(&mut self, pattern: Pattern, tempo: ProjectTempo) -> Option<Pattern> {
        real_time(|| {
            let start = pattern.count_in_start();
            self.start_pattern(pattern, tempo, start)
        })
    }

    /// Plays `song` once at `tempo`, from its Song Entry at index `from` on, which starts at
    /// the next frame [`Engine::process`] renders. Every entry plays its Pattern as
    /// [`Engine::play_pattern`] does, as many times as it repeats, each pass right after the
    /// one before. After the last entry playback stops: the looping Voices that Hits started
    /// and those of Gate Pads enter release, and the others play to the end of their Chops.
    /// Nothing plays when `song` has no entry at `from`.
    ///
    /// What played before stops first, as [`Engine::stop_playback`] does: Voices that still
    /// play out after the end of a Song enter release too. Returns the Song played before, if
    /// any: the caller drops it off the audio thread (ADR-0005). The engine keeps the Pattern
    /// played before until [`Engine::play_pattern`] or [`Engine::count_in_pattern`] returns
    /// it. What was queued won't play and comes back through [`Engine::released_pattern`] or
    /// [`Engine::released_song`].
    #[must_use = "the Song played before must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn play_song(&mut self, song: Song, from: usize, tempo: ProjectTempo) -> Option<Song> {
        real_time(|| {
            self.count_command();
            self.stop();
            self.song_ended = false;
            let position = SongPosition::new(from);
            // A Song with nothing to play never starts, so it doesn't end by itself either.
            if position.pattern(&song).is_some() {
                self.start_playback(Playing::Song(position), tempo, FineTicks::ZERO);
            }
            Handover::start(&mut self.song, song)
        })
    }

    /// Plays the edited Patterns of `song` from the next pass on, the first one of the next
    /// Song Entry included, in place of any Song queued before. The Song it replaces comes
    /// back through [`Engine::released_song`] then.
    ///
    /// `song` is the Song as [`Engine::play_song`] got it, with only its Patterns edited.
    /// Changes to its list of entries apply when it starts again: until then, pass the
    /// entries it started with, in the same order, those since moved or removed included. The
    /// engine goes on at the entry and the repeat it reached, and keeps the repeats `song`
    /// started with, whatever the ones passed here. It refuses a Song with more or fewer
    /// entries. It can't tell entries that were moved: each one plays the Pattern passed at
    /// its index.
    ///
    /// Returns the Song to drop now, off the audio thread (ADR-0005): the one queued before,
    /// the one played before if it was not taken back yet, or `song` itself when it is
    /// refused or no Song plays, which changes nothing.
    #[must_use = "the Song returned must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn queue_song(&mut self, mut song: Song) -> Option<Song> {
        real_time(|| {
            self.count_command();
            match (&self.playback, &mut self.song) {
                (
                    Some(Playback {
                        playing: Playing::Song(_),
                        ..
                    }),
                    Some(songs),
                ) if song.take_repeats_of(&songs.current) => songs.queue(song),
                _ => Some(song),
            }
        })
    }

    /// Plays `pattern`, another Pattern or an edited version of the playing one, from the
    /// end of the current pass, or of the Count-in, in place of any Pattern queued before.
    /// The Pattern it replaces comes back through [`Engine::released_pattern`] then.
    ///
    /// Returns the Pattern to drop now, off the audio thread (ADR-0005): the one queued
    /// before, the one played before if it was not taken back yet, or `pattern` itself
    /// when no Pattern plays in a loop: the Song goes on unchanged.
    #[must_use = "the Pattern returned must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn queue_pattern(&mut self, pattern: Pattern) -> Option<Pattern> {
        real_time(|| {
            self.count_command();
            match (&self.playback, &mut self.pattern) {
                (
                    Some(
                        playback @ Playback {
                            playing: Playing::Pattern,
                            ..
                        },
                    ),
                    Some(patterns),
                ) => {
                    // `pattern` makes the next pass. Pads pressed in that one, at its first
                    // frame, or in the Count-in before it are released with its length.
                    for pass in self.pressed_in.iter_mut().flatten() {
                        if playback.counting_in || pass.number > playback.pass {
                            pass.length = pattern.length_in_ticks();
                        }
                    }
                    patterns.queue(pattern)
                }
                _ => Some(pattern),
            }
        })
    }

    /// Which Song Entry plays and which of its repeats, or that the Song ended by itself.
    ///
    /// After [`Engine::process`], this is the report of the last frame it rendered: it changes
    /// with the buffer that has the first frame of a pass or, at the Song's end, the first
    /// frame after the last pass, wherever in the buffer that frame is. When several passes
    /// start in one buffer, only the last one is reported. [`Engine::play_song`] makes it the
    /// entry the Song starts from at once. [`Engine::queue_song`] never changes it.
    ///
    /// [`SongProgress::Ended`] stays until the next [`Engine::play_song`],
    /// [`Engine::play_pattern`] or [`Engine::count_in_pattern`]: [`Engine::stop_playback`]
    /// leaves it, as the Song was already over. Otherwise it is `None` while no Song plays:
    /// during a Pattern or a Count-in, after [`Engine::stop_playback`] stopped the Song, and
    /// after [`Engine::play_song`] got a Song without an entry to start from.
    #[must_use]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn song_progress(&self) -> Option<SongProgress> {
        real_time(|| match &self.playback {
            Some(Playback {
                playing: Playing::Song(position),
                ..
            }) => Some(position.progress()),
            _ => self.song_ended.then_some(SongProgress::Ended),
        })
    }

    /// Stops the Pattern or the Song. Every sounding Voice a Hit started enters release,
    /// whatever the Trigger Mode of its Pad, also those that still play out after the end of
    /// the Song; Voices [`Engine::press_pad`] started go on. The engine keeps the Pattern
    /// until [`Engine::play_pattern`] or [`Engine::count_in_pattern`] returns it, and the
    /// Song until [`Engine::play_song`] does. What was queued won't play and comes back
    /// through [`Engine::released_pattern`] or [`Engine::released_song`].
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn stop_playback(&mut self) {
        real_time(|| {
            self.count_command();
            self.stop();
        });
    }

    /// A Pattern the engine let go of, if any: one that a queued Pattern replaced, or one
    /// that [`Engine::play_pattern`], [`Engine::count_in_pattern`], [`Engine::play_song`] or
    /// [`Engine::stop_playback`] kept from playing. The caller drops it off the audio thread
    /// (ADR-0005).
    #[must_use = "the Pattern returned must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn released_pattern(&mut self) -> Option<Pattern> {
        real_time(|| self.pattern.as_mut()?.released())
    }

    /// A Song the engine let go of, if any: one that a queued Song replaced, or one that
    /// [`Engine::play_song`], [`Engine::play_pattern`], [`Engine::count_in_pattern`] or
    /// [`Engine::stop_playback`] kept from playing. The caller drops it off the audio thread
    /// (ADR-0005).
    #[must_use = "the Song returned must be dropped off the audio thread (ADR-0005)"]
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn released_song(&mut self) -> Option<Song> {
        real_time(|| self.song.as_mut()?.released())
    }

    /// Goes on playing the Pattern or the Song at `tempo`, from the exact position it
    /// reached, from the next frame [`Engine::process`] renders. Does nothing when neither
    /// plays.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn set_tempo(&mut self, tempo: ProjectTempo) {
        real_time(|| {
            if let Some(playback) = &mut self.playback {
                playback.tempo = tempo;
            }
        });
    }

    /// Makes the Metronome play as `metronome` from the next frame [`Engine::process`]
    /// renders. While it is on, it clicks on every beat of the playing Pattern's Time
    /// Signature, louder on beat 1 of each bar, and Swing doesn't move it. A click that
    /// already sounds goes on as it started.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn set_metronome(&mut self, metronome: Metronome) {
        real_time(|| self.clicks.metronome = metronome);
    }

    /// Renders the next `out.len()` frames into `out`, then reports where playback is
    /// ([`EngineMonitor::playback`]).
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        real_time(|| {
            self.rendered += out.len() as u64;
            let report = !out.is_empty();
            let mut rest = out;
            // Nothing starts in an empty buffer: a press may still come before the Hits
            // of the next frame.
            while !rest.is_empty() {
                let frames = self.play_due(rest.len());
                let (now, later) = rest.split_at_mut(frames);
                self.render(now);
                rest = later;
            }
            if report {
                self.report_playback();
            }
        });
    }
}

impl Engine {
    /// Counts a playback command for the reports.
    fn count_command(&mut self) {
        self.commands = self.commands.wrapping_add(1);
    }

    /// Reports where playback is at the last rendered frame.
    fn report_playback(&self) {
        // The next pass starts with the next frame, so `playback` is still as it was for this
        // one.
        let position = self.playback.as_ref().and_then(|playback| {
            let (stage, queued) = match (playback.playing, &self.pattern, &self.song) {
                (Playing::Pattern, Some(patterns), _) => {
                    let stage = if playback.counting_in {
                        let beat = patterns.current.count_in_beat_before(playback.next_beat);
                        PlaybackStage::CountIn { beat }
                    } else {
                        PlaybackStage::Pattern
                    };
                    (stage, patterns.is_queued())
                }
                (Playing::Song(_), _, Some(songs)) => (PlaybackStage::Song, songs.is_queued()),
                _ => return None,
            };
            let mut position = playback.position.previous_frame(playback.tempo);
            if !playback.counting_in {
                // The first frame of a pass can come less than half a frame before its start.
                position = position.max(PatternPosition::ZERO);
            }
            Some(PlaybackPosition {
                stage,
                pass: playback.pass,
                time: position.time(self.sample_rate),
                reached_at: OutputFrame(self.rendered - 1),
                queued,
            })
        });
        self.reports.report_playback(&PlaybackReport {
            commands: self.commands,
            position,
        });
    }

    /// Reports that `pad` is pressed or released at the next frame, if a Pattern or its
    /// Count-in plays.
    fn report_press(&mut self, pad: PadId, action: PressAction) {
        let Some((current, position)) = self.next_frame() else {
            return;
        };
        let pressed_in = &mut self.pressed_in[pad.index()];
        let pass = match action {
            PressAction::Pressed => *pressed_in.insert(current),
            // Pressed before playback started, it has no pass of its own.
            PressAction::Released => pressed_in.take().unwrap_or(current),
        };
        let time = (current.start + position).since(pass.start);
        self.reports.report_press(&PressReport {
            commands: self.commands,
            pad,
            action,
            time: time.time(self.sample_rate),
            pass: pass.number,
            pass_length: pass.length,
        });
    }

    /// The pass of the Pattern that the next frame to render is in, or the Count-in, and the
    /// position of that frame in it; `None` when no Pattern plays in a loop.
    fn next_frame(&self) -> Option<(Pass, PatternPosition)> {
        let playback = self.playback.as_ref()?;
        let (Playing::Pattern, Some(patterns)) = (playback.playing, &self.pattern) else {
            return None;
        };
        let end = PatternPosition::new(playback.end(&patterns.current), self.sample_rate);
        // `Engine::process` starts the next pass only when it renders its first frame.
        if playback.position.frames_until(end, playback.tempo) == 0 {
            let pass = Pass {
                number: playback.pass + 1,
                start: playback.pass_start + end,
                length: patterns.next().length_in_ticks(),
            };
            // That frame can come less than half a frame before the start of the pass.
            return Some((
                pass,
                playback.position.since(end).max(PatternPosition::ZERO),
            ));
        }
        let pattern = if playback.counting_in {
            patterns.next()
        } else {
            &patterns.current
        };
        let pass = Pass {
            number: playback.pass,
            start: playback.pass_start,
            length: pattern.length_in_ticks(),
        };
        Some((pass, playback.position))
    }

    /// [`Engine::play_pattern`] from `start`, which is negative for a Count-in.
    fn start_pattern(
        &mut self,
        pattern: Pattern,
        tempo: ProjectTempo,
        start: FineTicks,
    ) -> Option<Pattern> {
        self.count_command();
        self.stop();
        self.song_ended = false;
        self.start_playback(Playing::Pattern, tempo, start);
        Handover::start(&mut self.pattern, pattern)
    }

    /// Starts playing what `playing` says at `tempo`, from the position `start` of its first
    /// pass, which is negative for a Count-in.
    fn start_playback(&mut self, playing: Playing, tempo: ProjectTempo, start: FineTicks) {
        self.pressed_in = [None; PAD_COUNT];
        let counting_in = start < FineTicks::ZERO;
        self.playback = Some(Playback {
            playing,
            tempo,
            counting_in,
            pass: u32::from(!counting_in),
            pass_start: PatternPosition::ZERO,
            position: PatternPosition::new(start, self.sample_rate),
            next: 0,
            next_beat: start,
        });
    }

    /// [`Engine::stop_playback`], also before something else plays.
    fn stop(&mut self) {
        self.playback = None;
        if let Some(patterns) = &mut self.pattern {
            patterns.cancel();
        }
        if let Some(songs) = &mut self.song {
            songs.cancel();
        }
        self.release_voices(|voice, _| voice.started_by_hit());
    }

    /// Stops playback at the Song's own end: looping Voices and those of Gate Pads enter
    /// release, and the other ones that Hits started play out, unless their Pad turns into a
    /// Gate Pad.
    fn end_song(&mut self) {
        self.playback = None;
        self.song_ended = true;
        self.release_voices(|voice, mode| {
            voice.started_by_hit() && (voice.loop_crossfade.is_some() || mode == TriggerMode::Gate)
        });
    }

    /// Releases the Voices whose Hits end at the next frame, then starts the Hits of the
    /// playing Pattern and the click due there, and the next pass if it is due, or stops at
    /// the Song's end. Returns how many of the next `limit` frames to render before the next
    /// of any of these.
    fn play_due(&mut self, limit: usize) -> usize {
        let Some(playback) = &self.playback else {
            // Only Voices that play out after the Song's own end still sound: one whose Pad
            // turns into a Gate Pad enters release, as at the end.
            self.release_voices(|voice, mode| voice.started_by_hit() && mode == TriggerMode::Gate);
            return limit;
        };
        let (position, tempo) = (playback.position, playback.tempo);
        self.release_voices(|voice, mode| {
            voice.frames_until_hit_end(mode, position, tempo) == Some(0)
        });
        loop {
            let Some(playback) = &mut self.playback else {
                return limit;
            };
            let pattern = match playback.playing {
                Playing::Pattern => self.pattern.as_ref().map(|patterns| &patterns.current),
                Playing::Song(position) => self
                    .song
                    .as_ref()
                    .and_then(|songs| position.pattern(&songs.current)),
            };
            let Some(pattern) = pattern else {
                self.end_song();
                return limit;
            };
            let wait_for_beat = playback.wait_for_beat(pattern, self.sample_rate);
            if wait_for_beat == Some(0) {
                if self.clicks.metronome.on || playback.counting_in {
                    self.clicks.start(pattern.is_bar_start(playback.next_beat));
                }
                playback.next_beat = playback.next_beat + pattern.beat();
                continue;
            }
            let wait = playback.wait(pattern, self.sample_rate);
            if wait > 0 {
                let wait = self
                    .voices
                    .iter()
                    .flatten()
                    .filter_map(|voice| {
                        let mode = self.pads[voice.pad].settings.trigger_mode;
                        voice.frames_until_hit_end(mode, playback.position, playback.tempo)
                    })
                    .chain(wait_for_beat)
                    .fold(wait, u64::min);
                let frames = usize::try_from(wait).map_or(limit, |wait| wait.min(limit));
                playback.position.advance(frames, playback.tempo);
                return frames;
            }
            if let Some(&hit) = playback.next_hit(pattern) {
                playback.next += 1;
                let end = PatternPosition::new(pattern.end_of(&hit), self.sample_rate);
                self.start_voice(hit.pad, hit.velocity, Some(end));
            } else {
                let start = playback.start_next_pass(pattern, self.sample_rate);
                match &mut playback.playing {
                    Playing::Pattern => {
                        if let Some(patterns) = &mut self.pattern {
                            patterns.start_next_pass();
                        }
                    }
                    Playing::Song(position) => {
                        if let Some(songs) = &mut self.song {
                            songs.start_next_pass();
                            position.start_next_pass(&songs.current);
                        }
                    }
                }
                for voice in self.voices.iter_mut().flatten() {
                    voice.hit_end = voice.hit_end.map(|end| end.since(start));
                }
            }
        }
    }

    /// Renders the next `out.len()` frames of the Voices, the Metronome and the Source into
    /// `out`.
    fn render(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0.0, 0.0]);
        for slot in self.voices.iter_mut().chain(&mut self.stolen) {
            let Some(voice) = slot else { continue };
            let chop = match voice.chop {
                ChopSlot::Pad => &self.pads[voice.pad].chop,
                ChopSlot::Replaced(index) => &self.replaced[index],
            };
            let Some(chop) = chop else {
                *slot = None;
                continue;
            };
            let chop = chop.frames();
            for frame in out.iter_mut() {
                let Some(mut sample) = voice.next_frame(chop) else {
                    *slot = None;
                    break;
                };
                if let Some(filter) = &mut voice.filter {
                    sample = filter.process(sample);
                }
                let [left, right] = sample;
                if voice.fade.is_some_and(|fade| fade.elapsed >= fade.length) {
                    *slot = None;
                    break;
                }
                let gain = voice.gain();
                frame[0] += left * gain * voice.gains[0];
                frame[1] += right * gain * voice.gains[1];
                voice.played += 1;
                if let Some(fade) = &mut voice.fade {
                    fade.elapsed += 1;
                }
            }
        }
        self.clicks.render(out);
        if let Some(player) = self.source.as_mut().filter(|player| player.playing) {
            let frames = player.audio.frames();
            let rest = frames.get(player.position..).unwrap_or_default();
            for (frame, &[left, right]) in out.iter_mut().zip(rest) {
                frame[0] += left;
                frame[1] += right;
            }
            player.position += out.len().min(rest.len());
            player.playing = player.position < frames.len();
        }
    }

    /// [`Engine::press_pad`], also for a Hit, which ends at `hit_end`.
    fn start_voice(&mut self, pad: PadId, velocity: Velocity, hit_end: Option<PatternPosition>) {
        let settings = self.pads[pad].settings;
        if self.pads[pad].chop.is_none() {
            return;
        }
        if settings.voice_mode == VoiceMode::Mono {
            self.stop_voices(|voice, _| voice == pad);
        }
        if let Some(group) = settings.choke_group {
            self.stop_voices(|voice, pads| {
                voice != pad && pads[voice].settings.choke_group == Some(group)
            });
        }
        let slot = self.free_slot();
        if let Some(voice) = self.voices[slot].take() {
            self.steal(voice);
        }
        self.voices[slot] = Some(Voice::new(
            pad,
            velocity,
            self.started,
            hit_end,
            &settings,
            self.sample_rate,
        ));
        self.started += 1;
    }

    /// The index of a free Voice slot, or of the Voice to steal when none is free.
    fn free_slot(&self) -> usize {
        let oldest = |in_release: bool| {
            self.voices
                .iter()
                .enumerate()
                .filter_map(|(slot, voice)| Some((slot, (*voice)?)))
                .filter(|(_, voice)| !in_release || voice.stage != Stage::Sounding)
                .min_by_key(|(_, voice)| voice.started)
                .map(|(slot, _)| slot)
        };
        self.voices
            .iter()
            .position(Option::is_none)
            .or_else(|| oldest(true))
            .or_else(|| oldest(false))
            .expect("with every slot taken, some Voice is the oldest")
    }

    /// Lets `voice`, stolen to make room, fade out over [`STOP_FADE`] unless it already
    /// is. When [`MAX_VOICES`] stolen Voices still fade, the oldest of them ends at once.
    fn steal(&mut self, mut voice: Voice) {
        voice.stop(self.frames_in(STOP_FADE).max(1));
        let slot = self
            .stolen
            .iter()
            .position(Option::is_none)
            .or_else(|| {
                (0..MAX_VOICES).min_by_key(|&slot| self.stolen[slot].map(|voice| voice.started))
            })
            .expect("there are stolen Voice slots");
        self.stolen[slot] = Some(voice);
    }

    /// Fades out, over [`STOP_FADE`], every Voice not already stopping whose Pad
    /// `stops` accepts, given the Pads.
    fn stop_voices(&mut self, stops: impl Fn(PadId, &Pads) -> bool) {
        let frames = self.frames_in(STOP_FADE).max(1);
        for voice in self.voices.iter_mut().flatten() {
            if stops(voice.pad, &self.pads) {
                voice.stop(frames);
            }
        }
    }

    /// Starts the release stage of every sounding Voice that `releases` accepts, given
    /// the Trigger Mode of its Pad. Without a release the Voice ends now, so one that starts
    /// at the same frame takes its slot instead of stealing another.
    fn release_voices(&mut self, releases: impl Fn(&Voice, TriggerMode) -> bool) {
        for slot in &mut self.voices {
            let Some(voice) = slot else { continue };
            let settings = &self.pads[voice.pad].settings;
            if voice.stage != Stage::Sounding || !releases(voice, settings.trigger_mode) {
                continue;
            }
            let frames = frames_in(settings.release, self.sample_rate);
            if frames == 0 {
                *slot = None;
            } else {
                voice.stage = Stage::Release;
                voice.fade_out(frames);
            }
        }
    }

    /// `duration` in whole frames at the engine rate, rounded down.
    fn frames_in(&self, duration: Duration) -> usize {
        frames_in(duration, self.sample_rate)
    }
}

/// `duration` in whole frames at `sample_rate`, rounded down.
pub(crate) fn frames_in(duration: Duration, sample_rate: SampleRate) -> usize {
    (duration.as_secs_f64() * f64::from(sample_rate.hz())) as usize
}

/// Runs `f`, which is engine processing. With the `alloc-guard` feature (tests only),
/// it runs under `assert_no_alloc`, except in the RTSan job, where the sanitizer
/// watches the same code and must see the allocations itself.
#[inline(always)]
fn real_time<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(all(feature = "alloc-guard", not(s4mpler_rtsan)))]
    return assert_no_alloc::assert_no_alloc(f);
    #[cfg(not(all(feature = "alloc-guard", not(s4mpler_rtsan))))]
    f()
}
