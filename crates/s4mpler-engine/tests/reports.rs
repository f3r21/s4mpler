//! Seam 1 of ADR-0010: what the engine reports about playback and about each Pad press (#130).
//! Expected ticks come from the formula of the M2 spec (#78) in whole numbers, or are worked
//! out by hand at 250 BPM and 48 kHz, where a tick is 12 frames.
//!
//! The tests drive [`Engine`] directly, as the note in ADR-0010 says: the offline render returns
//! only audio, not what the engine reports. Processing runs under `assert_no_alloc` (ADR-0005).

mod support;

use std::sync::atomic::{AtomicBool, Ordering};

use s4mpler_engine::{
    Bank, Bars, DroppedPresses, Engine, EngineMonitor, OutputFrame, PadId, Pads, Pattern,
    PatternTime, PlaybackPosition, PlaybackReport, PlaybackStage, PressAction, PressReport,
    ProjectTempo, Repeats, SampleRate, Song, SongEntry, TickCount, TimeSignature, Velocity,
};

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);

/// Frames in a tick at 250 BPM.
const TICK: usize = 12;
/// Frames in a bar of 4/4 at 250 BPM: 3840 ticks.
const BAR: usize = 3_840 * TICK;

/// Every Time Signature with the length of its beats and of its bar, in ticks, from the spec.
const TIME_SIGNATURES: [(TimeSignature, u64, u64); 5] = [
    (TimeSignature::ThreeFour, 960, 2_880),
    (TimeSignature::FourFour, 960, 3_840),
    (TimeSignature::FiveFour, 960, 4_800),
    (TimeSignature::SixEight, 480, 2_880),
    (TimeSignature::SevenEight, 480, 3_360),
];

fn pad(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("Pad numbers run from 1 to 16")
}

/// The tempo of `tenths` tenths of a BPM.
fn tempo(tenths: u16) -> ProjectTempo {
    ProjectTempo::from_tenths(tenths).expect("tempos run from 40 to 250 BPM")
}

/// An empty Pattern of `bars` bars of `time_signature`.
fn pattern(bars: u8, time_signature: TimeSignature) -> Pattern {
    let bars = Bars::new(bars).expect("a Pattern has 1 to 4 bars");
    Pattern::new(bars, time_signature, Vec::new()).expect("there are no Hits to refuse")
}

/// A Song that plays each Pattern as many times as it says.
fn song(entries: &[(Pattern, u8)]) -> Song {
    Song {
        entries: entries
            .iter()
            .map(|(pattern, repeats)| SongEntry {
                pattern: pattern.clone(),
                repeats: Repeats::new(*repeats).expect("an entry repeats 1 to 99 times"),
            })
            .collect(),
    }
}

/// An engine whose Pads hold no Chops, and what reads its reports.
fn engine() -> (Engine, EngineMonitor) {
    let engine = Engine::new(SAMPLE_RATE, Pads::new()).expect("there are no Chops");
    let monitor = engine.monitor();
    (engine, monitor)
}

/// Renders `frames` frames in one buffer.
fn render(engine: &mut Engine, frames: usize) {
    engine.process(&mut vec![[0.0; 2]; frames]);
}

fn press(engine: &mut Engine, number: u8) {
    engine.press_pad(pad(number), Velocity::MAX);
}

/// Every press and release `monitor` has not read yet.
fn presses(monitor: &mut EngineMonitor) -> Vec<PressReport> {
    std::iter::from_fn(|| monitor.next_press().expect("none was dropped")).collect()
}

/// The report of a Pad of Bank A.
fn report(
    commands: u32,
    number: u8,
    action: PressAction,
    time: f64,
    (pass, length): (u32, u32),
) -> PressReport {
    PressReport {
        commands,
        pad: pad(number),
        action,
        time: PatternTime(time),
        pass,
        pass_length: TickCount(length),
    }
}

/// The frame of `ticks` ticks at `tenths` tenths of a BPM, by the spec's formula:
/// round(ticks / 960 × 60 / T × sample rate), halves up.
fn frame_of(ticks: u64, tenths: u16) -> u64 {
    let one_frame = 960 * u64::from(tenths);
    (2 * ticks * 600 * u64::from(SAMPLE_RATE.hz()) + one_frame) / (2 * one_frame)
}

#[test]
fn issue_130_the_playback_report_follows_the_count_in_the_loop_and_a_queued_pattern() {
    /// Frames rendered before playback starts.
    const BEFORE: usize = 100;
    /// Frames per buffer, so that passes start anywhere in one.
    const BUFFER: usize = 397;

    for (time_signature, beat, bar) in TIME_SIGNATURES {
        for tenths in [400, 2_500] {
            // The Count-in, two passes of a bar, then two of two bars of 3/4.
            let queued_length = 2 * 2_880;
            let starts = [0, bar, 2 * bar, 3 * bar, 3 * bar + queued_length];
            let end = 3 * bar + 2 * queued_length;

            let (mut engine, monitor) = engine();
            render(&mut engine, BEFORE);
            assert_eq!(
                engine.count_in_pattern(pattern(1, time_signature), tempo(tenths)),
                None
            );
            let mut last = 0;
            let mut passes = Vec::new();
            let mut commands = 1;
            loop {
                last += BUFFER as u64;
                if last > frame_of(end, tenths) {
                    break;
                }
                render(&mut engine, BUFFER);

                let frame = last - 1;
                let pass = starts
                    .iter()
                    .rposition(|&start| frame_of(start, tenths) <= frame)
                    .expect("the Count-in starts at frame 0");
                let context = format!("{time_signature:?}, {tenths} tenths, frame {frame}");
                let report = monitor.playback();
                assert_eq!(report.commands, commands, "{context}");
                let position = report.position.expect("it plays");
                assert_eq!(position.pass, pass as u32, "{context}");
                assert_eq!(
                    position.reached_at,
                    OutputFrame(BEFORE as u64 + frame),
                    "{context}"
                );
                let stage = if pass == 0 {
                    let beats = (0..bar / beat)
                        .filter(|n| frame_of(n * beat, tenths) <= frame)
                        .count();
                    PlaybackStage::CountIn { beat: beats as u8 }
                } else {
                    PlaybackStage::Pattern
                };
                assert_eq!(position.stage, stage, "{context}");
                assert_eq!(position.queued, commands == 2 && pass < 3, "{context}");

                // The time of the frame, in units of 1 / (600 × rate) of a tick. The report may
                // differ by half a frame where a pass starts between two frames.
                let one_frame = i64::from(tenths) * 960;
                let units = 600 * i64::from(SAMPLE_RATE.hz());
                // The Count-in's time counts up to the first pass.
                let start = if pass == 0 { bar } else { starts[pass] };
                let exact = frame as i64 * one_frame - start as i64 * units;
                let off = position.time.0 - exact as f64 / units as f64;
                let half_a_frame = one_frame as f64 / units as f64 / 2.0;
                assert!(off.abs() <= half_a_frame + 1e-6, "{context}: off by {off}");
                assert_eq!(position.time.0 < 0.0, pass == 0, "{context}");

                passes.push(pass);
                if pass == 2 && commands == 1 {
                    let next = pattern(2, TimeSignature::ThreeFour);
                    assert_eq!(engine.queue_pattern(next), None);
                    commands = 2;
                }
            }
            passes.dedup();
            assert_eq!(passes, [0, 1, 2, 3, 4]);
        }
    }
}

#[test]
fn issue_130_the_playback_report_tells_the_song_from_silence_and_counts_the_commands() {
    let one_bar = || pattern(1, TimeSignature::FourFour);
    let (mut engine, monitor) = engine();
    let nothing = |commands| PlaybackReport {
        commands,
        position: None,
    };
    let in_song = |commands, pass, time: f64, reached_at, queued| PlaybackReport {
        commands,
        position: Some(PlaybackPosition {
            stage: PlaybackStage::Song,
            pass,
            time: PatternTime(time),
            reached_at: OutputFrame(reached_at),
            queued,
        }),
    };
    assert_eq!(monitor.playback(), nothing(0), "before the first buffer");

    // The last frame of a buffer of 12 n + 1 frames is at tick n.
    assert_eq!(
        engine.play_song(song(&[(one_bar(), 3)]), 0, tempo(2_500)),
        None
    );
    assert_eq!(monitor.playback(), nothing(0), "not rendered yet");
    render(&mut engine, 100 * TICK + 1);
    assert_eq!(monitor.playback(), in_song(1, 1, 100.0, 1_200, false));

    // A Pattern queued while the Song plays changes nothing, but it was applied.
    assert_eq!(engine.queue_pattern(one_bar()), Some(one_bar()));
    assert_eq!(engine.queue_song(song(&[(one_bar(), 3)])), None);
    render(&mut engine, 100 * TICK);
    assert_eq!(monitor.playback(), in_song(3, 1, 200.0, 2_400, true));
    render(&mut engine, BAR);
    assert_eq!(monitor.playback(), in_song(3, 2, 200.0, 48_480, false));

    // An empty buffer has no last frame.
    render(&mut engine, 0);
    assert_eq!(monitor.playback(), in_song(3, 2, 200.0, 48_480, false));

    render(&mut engine, 2 * BAR);
    assert_eq!(monitor.playback(), nothing(3), "the Song ended");
    engine.stop_playback();
    render(&mut engine, 1);
    assert_eq!(monitor.playback(), nothing(4), "stopped");
}

#[test]
fn issue_130_a_press_in_the_count_in_is_before_the_first_pass() {
    let (mut engine, mut monitor) = engine();
    drop(engine.count_in_pattern(pattern(1, TimeSignature::FourFour), tempo(2_500)));

    press(&mut engine, 1);
    render(&mut engine, BAR - 100 * TICK);
    press(&mut engine, 2);
    render(&mut engine, 50 * TICK);
    engine.release_pad(pad(1));
    // Pad A2 is held into the first pass.
    render(&mut engine, 50 * TICK + 200 * TICK);
    engine.release_pad(pad(2));

    let count_in = (0, 3_840);
    assert_eq!(
        presses(&mut monitor),
        [
            report(1, 1, PressAction::Pressed, -3_840.0, count_in),
            report(1, 2, PressAction::Pressed, -100.0, count_in),
            report(1, 1, PressAction::Released, -50.0, count_in),
            report(1, 2, PressAction::Released, 200.0, count_in),
        ]
    );
}

#[test]
fn issue_130_a_release_after_the_loop_point_is_past_the_end_of_the_pass_of_its_press() {
    let (mut engine, mut monitor) = engine();
    drop(engine.play_pattern(pattern(1, TimeSignature::FourFour), tempo(2_500)));

    press(&mut engine, 1);
    render(&mut engine, 3_800 * TICK);
    press(&mut engine, 2);
    // To tick 60 of the second pass.
    render(&mut engine, 100 * TICK);
    engine.release_pad(pad(2));
    press(&mut engine, 2);
    render(&mut engine, 2 * BAR);
    engine.release_pad(pad(1));
    engine.release_pad(pad(2));

    assert_eq!(
        presses(&mut monitor),
        [
            report(1, 1, PressAction::Pressed, 0.0, (1, 3_840)),
            report(1, 2, PressAction::Pressed, 3_800.0, (1, 3_840)),
            report(1, 2, PressAction::Released, 3_900.0, (1, 3_840)),
            report(1, 2, PressAction::Pressed, 60.0, (2, 3_840)),
            // Both in the fourth pass.
            report(
                1,
                1,
                PressAction::Released,
                3.0 * 3_840.0 + 60.0,
                (1, 3_840)
            ),
            report(
                1,
                2,
                PressAction::Released,
                2.0 * 3_840.0 + 60.0,
                (2, 3_840)
            ),
        ]
    );
}

#[test]
fn issue_130_the_first_frame_of_a_pass_and_a_press_at_it_are_in_that_pass() {
    // At 93.7 BPM a bar of 4/4 is 122 945.57 frames: passes start between two frames.
    for tenths in [937, 2_500] {
        let (mut engine, mut monitor) = engine();
        drop(engine.count_in_pattern(pattern(1, TimeSignature::FourFour), tempo(tenths)));
        let half_a_frame = f64::from(tenths) * 960.0 / (600.0 * 48_000.0) / 2.0;

        let mut rendered = 0;
        for pass in 1..=4_u32 {
            let first = frame_of(3_840 * u64::from(pass), tenths);
            render(&mut engine, (first - 1 - rendered) as usize);
            press(&mut engine, 1);
            render(&mut engine, 1);
            press(&mut engine, 2);
            render(&mut engine, 1);
            rendered = first + 1;

            let reports = presses(&mut monitor);
            assert_eq!(reports.len(), 2);
            let [before, at] = [reports[0], reports[1]];
            assert_eq!([before.pass, at.pass], [pass - 1, pass]);
            let end = if pass == 1 { 0.0 } else { 3_840.0 };
            assert!(
                before.time.0 < end && before.time.0 > end - 3.1 * half_a_frame,
                "pass {pass} at {tenths}: {before:?}"
            );
            assert!(
                (0.0..=half_a_frame).contains(&at.time.0),
                "pass {pass} at {tenths}: {at:?}"
            );
            let position = monitor.playback().position.expect("it plays");
            assert_eq!((position.pass, position.time), (pass, at.time));
        }
    }
}

#[test]
fn issue_130_a_press_is_measured_against_the_length_of_the_pass_that_sounds() {
    let (mut engine, mut monitor) = engine();
    drop(engine.play_pattern(pattern(2, TimeSignature::FourFour), tempo(2_500)));

    render(&mut engine, 1_000 * TICK);
    // Shortened to a bar, from the next pass on.
    assert_eq!(
        engine.queue_pattern(pattern(1, TimeSignature::FourFour)),
        None
    );
    render(&mut engine, 4_000 * TICK);
    press(&mut engine, 1);
    // To tick 100 of the second pass.
    render(&mut engine, (2_680 + 100) * TICK);
    engine.release_pad(pad(1));
    press(&mut engine, 2);

    assert_eq!(
        presses(&mut monitor),
        [
            report(2, 1, PressAction::Pressed, 5_000.0, (1, 7_680)),
            report(2, 1, PressAction::Released, 7_780.0, (1, 7_680)),
            report(2, 2, PressAction::Pressed, 100.0, (2, 3_840)),
        ]
    );

    // At the first frame of the pass, before any of it is rendered, too.
    let (mut engine, mut monitor) = self::engine();
    drop(engine.play_pattern(pattern(2, TimeSignature::FourFour), tempo(2_500)));
    assert_eq!(
        engine.queue_pattern(pattern(1, TimeSignature::FourFour)),
        None
    );
    render(&mut engine, 2 * BAR);
    press(&mut engine, 1);
    assert_eq!(
        presses(&mut monitor),
        [report(2, 1, PressAction::Pressed, 0.0, (2, 3_840))]
    );

    // In the Count-in, it is the length of the Pattern that plays first.
    drop(engine.count_in_pattern(pattern(2, TimeSignature::FourFour), tempo(2_500)));
    drop(engine.queue_pattern(pattern(1, TimeSignature::ThreeFour)));
    render(&mut engine, BAR - 10 * TICK);
    press(&mut engine, 1);
    assert_eq!(
        presses(&mut monitor),
        [report(4, 1, PressAction::Pressed, -10.0, (0, 2_880))]
    );
}

#[test]
fn issue_130_a_release_has_the_length_of_a_pattern_queued_after_the_press() {
    let long = || pattern(2, TimeSignature::FourFour);
    let short = || pattern(1, TimeSignature::FourFour);

    // Pad A1 is pressed in the second pass, before its first frame is rendered: the Pattern
    // queued next still plays in that pass.
    let (mut engine, mut monitor) = engine();
    drop(engine.play_pattern(long(), tempo(2_500)));
    render(&mut engine, BAR);
    press(&mut engine, 2);
    render(&mut engine, BAR);
    press(&mut engine, 1);
    assert_eq!(engine.queue_pattern(short()), None);
    render(&mut engine, 100 * TICK);
    engine.release_pad(pad(1));
    engine.release_pad(pad(2));
    assert_eq!(
        presses(&mut monitor)[2..],
        [
            report(2, 1, PressAction::Released, 100.0, (2, 3_840)),
            // The first pass keeps its length.
            report(2, 2, PressAction::Released, 7_780.0, (1, 7_680)),
        ]
    );

    // The same for a press in the Count-in.
    drop(engine.count_in_pattern(long(), tempo(2_500)));
    press(&mut engine, 1);
    drop(engine.queue_pattern(short()));
    render(&mut engine, BAR + 100 * TICK);
    // Too late for the first pass.
    drop(engine.queue_pattern(long()));
    engine.release_pad(pad(1));
    assert_eq!(
        presses(&mut monitor)[1..],
        [report(5, 1, PressAction::Released, 100.0, (0, 3_840))]
    );
}

#[test]
fn issue_130_only_presses_while_a_pattern_or_its_count_in_plays_are_reported() {
    let one_bar = || pattern(1, TimeSignature::FourFour);
    let (mut engine, mut monitor) = engine();

    press(&mut engine, 1);
    engine.release_pad(pad(1));
    render(&mut engine, 100);
    assert_eq!(presses(&mut monitor), [], "nothing plays");

    drop(engine.play_song(song(&[(one_bar(), 1)]), 0, tempo(2_500)));
    press(&mut engine, 1);
    render(&mut engine, 100);
    engine.release_pad(pad(1));
    assert_eq!(presses(&mut monitor), [], "the Song plays");

    drop(engine.play_pattern(one_bar(), tempo(2_500)));
    render(&mut engine, BAR);
    press(&mut engine, 1);
    assert_eq!(
        presses(&mut monitor),
        [report(2, 1, PressAction::Pressed, 0.0, (2, 3_840))]
    );
    engine.stop_playback();
    engine.release_pad(pad(1));
    press(&mut engine, 1);
    assert_eq!(presses(&mut monitor), [], "stopped");

    // Pad A1 is still held from before this playback.
    drop(engine.play_pattern(one_bar(), tempo(2_500)));
    render(&mut engine, 10 * TICK);
    engine.release_pad(pad(1));
    assert_eq!(
        presses(&mut monitor),
        [report(4, 1, PressAction::Released, 10.0, (1, 3_840))]
    );
}

#[test]
fn issue_130_a_full_queue_drops_the_oldest_presses_and_says_how_many() {
    let (mut engine, mut monitor) = engine();
    drop(engine.play_pattern(pattern(1, TimeSignature::FourFour), tempo(2_500)));

    // The queue holds 256: one press per tick, 300 of them.
    for _ in 0..300 {
        press(&mut engine, 1);
        render(&mut engine, TICK);
    }
    let mut late = engine.monitor();

    assert_eq!(monitor.next_press(), Err(DroppedPresses(44)));
    let times: Vec<f64> = presses(&mut monitor).iter().map(|p| p.time.0).collect();
    let expected: Vec<f64> = (44..300).map(f64::from).collect();
    assert_eq!(times, expected);

    press(&mut engine, 1);
    let next = [report(1, 1, PressAction::Pressed, 300.0, (1, 3_840))];
    assert_eq!(presses(&mut monitor), next);
    assert_eq!(presses(&mut late), next, "only what came after it was made");
}

#[test]
fn issue_130_another_thread_never_reads_a_report_half_written() {
    /// Buffers of one tick, each with a press.
    const BUFFERS: u32 = 200_000;
    let (mut engine, mut monitor) = engine();
    drop(engine.play_pattern(pattern(1, TimeSignature::FourFour), tempo(2_500)));
    let done = AtomicBool::new(false);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut out = [[0.0; 2]; TICK];
            for _ in 0..BUFFERS {
                press(&mut engine, 1);
                engine.process(&mut out);
            }
            done.store(true, Ordering::Release);
        });

        // The press of buffer n is at tick n since playback started.
        let mut next = 0;
        loop {
            let finished = done.load(Ordering::Acquire);
            if let Some(position) = monitor.playback().position {
                let OutputFrame(frame) = position.reached_at;
                let pass_start = f64::from(position.pass - 1) * 3_840.0;
                let ticks = frame as f64 / TICK as f64;
                let off = pass_start + position.time.0 - ticks;
                assert!(off.abs() < 1e-6, "{position:?} is off by {off}");
            }
            match monitor.next_press() {
                Ok(Some(press)) => {
                    let tick = f64::from(press.pass - 1) * 3_840.0 + press.time.0;
                    assert_eq!(tick, next as f64);
                    next += 1;
                }
                Ok(None) if finished => break,
                Ok(None) => {}
                Err(DroppedPresses(dropped)) => next += dropped,
            }
        }
        assert_eq!(next, u64::from(BUFFERS), "every press was read or dropped");
    });
}
