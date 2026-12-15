//! Seam 3 of ADR-0010: the Mixdown Export of the current Pattern and of the Song, read back as a
//! WAV file and compared with the engine's offline render (seam 1), its oracle, and with lengths
//! and levels worked out by hand.

use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use s4mpler_app::{Exported, SourceAudio, export_mixdown};
use s4mpler_engine::{self as engine, FrameCount, RenderSettings, SampleRate, StereoBuffer};
use s4mpler_media::WavFormat;
use s4mpler_project::{
    Bank, Bars, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, Filter, FilterType,
    Hit, OpenProject, PadId, PadSettings, Pan, PatternId, Project, ProjectTempo, Release, Repeats,
    Resonance, Semitones, SongEntry, Source, SourceFrames, SourceId, Swing, SwingAmount,
    SwingResolution, Ticks, TimeSignature, TriggerMode, Velocity, VoiceMode, Volume,
};

const RATE: SampleRate = SampleRate::from_hz(48_000);

/// A Pad of the tests: its number in Bank A, the frames of the Source its Chop holds, and its
/// Pad Settings as the Project keeps them and as the engine plays them.
struct TestPad {
    number: u8,
    chop: Range<usize>,
    settings: PadSettings,
    engine: engine::PadSettings,
}

/// A Hit of the tests: the Pad's number in Bank A, the tick, the velocity and the length.
type TestHit = (u8, u32, u8, u32);

fn a(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("Pads 1 to 16")
}

fn engine_a(number: u8) -> engine::PadId {
    engine::PadId::new(engine::Bank::A, number).expect("Pads 1 to 16")
}

/// A new Project whose one Source holds `source` at 48 kHz, with the Chops and Pad Settings of
/// `pads` and `hits` in its first Pattern, edited first by `edits`; with the Source's audio and
/// the Pads as the engine plays them.
fn project(
    source: &[[f32; 2]],
    pads: &[TestPad],
    edits: Vec<Edit>,
    hits: &[TestHit],
) -> (OpenProject, SourceAudio, engine::Pads) {
    let id = SourceId(0);
    let mut open = OpenProject::new(Project::new());
    let pattern = open.project().patterns()[0].id;
    let mut all = vec![Edit::AddSource(Source {
        id,
        file_name: "source.wav".to_owned(),
        content_hash: ContentHash("sha256:test".to_owned()),
        sample_rate: RATE.hz(),
        channels: Channels::Stereo,
        length: SourceFrames(source.len() as u64),
    })];
    let mut engine_pads = engine::Pads::new();
    for pad in pads {
        all.push(Edit::CreateChop {
            chop: Chop {
                source: id,
                start: SourceFrames(pad.chop.start as u64),
                end: SourceFrames(pad.chop.end as u64),
            },
            selected: a(pad.number),
            bank: Bank::A,
        });
        all.push(Edit::SetPadSettings {
            pad: a(pad.number),
            settings: pad.settings,
        });
        let engine_pad = &mut engine_pads[engine_a(pad.number)];
        engine_pad.chop = Some(StereoBuffer::new(RATE, source[pad.chop.clone()].to_vec()));
        engine_pad.settings = pad.engine;
    }
    all.extend(edits);
    for edit in all {
        open.apply(edit).expect("the edit fits the Project");
    }
    add_hits(&mut open, pattern, hits);
    let audio = HashMap::from([(id, StereoBuffer::new(RATE, source.to_vec()))]);
    (open, audio, engine_pads)
}

/// Adds `hits` to `pattern` of `open`.
fn add_hits(open: &mut OpenProject, pattern: PatternId, hits: &[TestHit]) {
    for &(number, tick, velocity, length) in hits {
        let hit = Hit {
            tick: Ticks(tick),
            pad: a(number),
            velocity: Velocity::new(velocity).expect("1 to 127"),
            length: Ticks(length),
        };
        open.apply(Edit::AddHit { pattern, hit })
            .expect("the Hit fits the Pattern");
    }
}

/// Gives `pattern` of `open` `bars` bars of `time_signature`.
fn set_meter(open: &mut OpenProject, pattern: PatternId, time_signature: TimeSignature, bars: u8) {
    let bars = Bars::new(bars).expect("1 to 4");
    for edit in [
        Edit::SetTimeSignature {
            pattern,
            time_signature,
        },
        Edit::SetPatternBars { pattern, bars },
    ] {
        open.apply(edit).expect("set the meter");
    }
}

/// Adds to `open` a Pattern of `bars` bars of `time_signature` that holds `hits`, and returns
/// its id.
fn add_pattern(
    open: &mut OpenProject,
    time_signature: TimeSignature,
    bars: u8,
    hits: &[TestHit],
) -> PatternId {
    open.apply(Edit::CreatePattern).expect("room for a Pattern");
    let pattern = open.project().patterns().last().expect("a Pattern").id;
    set_meter(open, pattern, time_signature, bars);
    add_hits(open, pattern, hits);
    pattern
}

/// Makes `entries`, each a Pattern of `open` and how many times it repeats, the Song of `open`.
fn set_song(open: &mut OpenProject, entries: &[(PatternId, u8)]) {
    for &(pattern, repeats) in entries {
        let repeats = Repeats::new(repeats).expect("1 to 99");
        open.apply(Edit::AddSongEntry(SongEntry { pattern, repeats }))
            .expect("room for a Song Entry");
    }
}

/// A Source of 72 000 frames: a different tone on each channel.
fn tones() -> Vec<[f32; 2]> {
    (0..72_000)
        .map(|frame| {
            let t = f64::from(frame);
            [
                (0.6 * (t * 0.0287).sin()) as f32,
                (0.4 * (t * 0.0431).cos()) as f32,
            ]
        })
        .collect()
}

/// The Hits of the swung 7/8 Pattern. A2's second Hit is held past the Pattern's end and A3
/// loops at it; A4's second Hit plays out after it.
const SWUNG_HITS: [TestHit; 8] = [
    (1, 0, 127, 240),
    (1, 1_440, 90, 240),
    (3, 480, 100, 240),
    (3, 3_120, 110, 240),
    (2, 960, 110, 1_200),
    (2, 2_880, 80, 960),
    (4, 2_400, 70, 240),
    (4, 3_240, 120, 240),
];

/// A Project with one bar of 7/8 at 93.7 BPM, Swing 62 % at 1/8 and [`SWUNG_HITS`] on four
/// Pads of [`tones`]: a One-shot Pad in Choke Group 1, a tuned and panned Gate Pad, a looping,
/// filtered One-shot Pad in the same Choke Group, and a reversed Poly Pad. With the Sources'
/// audio, the Pads as the engine plays them and the Pattern as the engine plays it.
fn swung_seven_eight() -> (OpenProject, SourceAudio, engine::Pads, engine::Pattern) {
    let group = Some(engine::ChokeGroup::new(1).expect("1 to 8"));
    let pads = [
        TestPad {
            number: 1,
            chop: 0..9_600,
            settings: PadSettings {
                volume: Volume::new(-3.0).expect("in range"),
                choke_group: ChokeGroup::new(1).expect("in range"),
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                volume: -3.0,
                choke_group: group,
                ..engine::PadSettings::default()
            },
        },
        TestPad {
            number: 2,
            chop: 9_600..57_600,
            settings: PadSettings {
                trigger_mode: TriggerMode::Gate,
                release: Release::new(0.25).expect("in range"),
                pan: Pan::new(-40).expect("in range"),
                semitones: Semitones::new(3).expect("in range"),
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                trigger_mode: engine::TriggerMode::Gate,
                release: Duration::from_millis(250),
                pan: -40,
                semitones: 3,
                ..engine::PadSettings::default()
            },
        },
        TestPad {
            number: 3,
            chop: 57_600..62_400,
            settings: PadSettings {
                looping: true,
                cents: Cents::new(-30).expect("in range"),
                filter: Filter {
                    filter_type: FilterType::LowPass,
                    cutoff: Cutoff::new(2_000.0).expect("in range"),
                    resonance: Resonance::new(30.0).expect("in range"),
                },
                release: Release::new(0.1).expect("in range"),
                choke_group: ChokeGroup::new(1).expect("in range"),
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                looping: true,
                cents: -30,
                filter: engine::Filter {
                    filter_type: engine::FilterType::LowPass,
                    cutoff: 2_000.0,
                    resonance: 30.0,
                },
                release: Duration::from_millis(100),
                choke_group: group,
                ..engine::PadSettings::default()
            },
        },
        TestPad {
            number: 4,
            chop: 62_400..72_000,
            settings: PadSettings {
                reverse: true,
                voice_mode: VoiceMode::Poly,
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                reverse: true,
                voice_mode: engine::VoiceMode::Poly,
                ..engine::PadSettings::default()
            },
        },
    ];
    let pattern = Project::new().patterns()[0].id;
    let edits = vec![
        Edit::SetProjectTempo(ProjectTempo::from_tenths(937).expect("93.7 BPM")),
        Edit::SetTimeSignature {
            pattern,
            time_signature: TimeSignature::SevenEight,
        },
        Edit::SetSwing {
            pattern,
            swing: Swing {
                amount: SwingAmount::new(62).expect("50 to 75"),
                resolution: SwingResolution::Eighth,
            },
        },
    ];
    let (open, sources, pads) = project(&tones(), &pads, edits, &SWUNG_HITS);
    let bars = engine::Bars::new(1).expect("1 to 4");
    let hits = engine_hits(&SWUNG_HITS);
    let pattern = engine::Pattern::new(bars, engine::TimeSignature::SevenEight, hits)
        .expect("the Hits fit")
        .with_swing(engine::Swing {
            amount: engine::SwingAmount::new(62).expect("50 to 75"),
            resolution: engine::SwingResolution::Eighth,
        });
    (open, sources, pads, pattern)
}

/// `hits` as the engine plays them.
fn engine_hits(hits: &[TestHit]) -> Vec<engine::Hit> {
    hits.iter()
        .map(|&(number, tick, velocity, length)| engine::Hit {
            tick: engine::Tick(tick),
            pad: engine_a(number),
            velocity: engine::Velocity::new(velocity).expect("1 to 127"),
            length: engine::TickCount(length),
        })
        .collect()
}

fn render_settings(length: usize) -> RenderSettings {
    RenderSettings {
        sample_rate: RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    }
}

/// The frames of the 32-bit float WAV file at `path`, after checking that it is stereo at
/// 48 kHz.
fn read_float(path: &Path) -> Vec<[f32; 2]> {
    let mut reader = hound::WavReader::open(path).expect("open the Mixdown");
    let spec = reader.spec();
    assert_eq!(
        spec,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        }
    );
    let samples: Vec<f32> = reader
        .samples()
        .collect::<Result<_, _>>()
        .expect("read the samples");
    samples.as_chunks::<2>().0.to_vec()
}

/// The first frame where `actual` and `expected` differ, if any, or their lengths if those
/// differ.
fn first_difference(actual: &[[f32; 2]], expected: &[[f32; 2]]) -> Option<String> {
    if let Some(frame) = (0..actual.len().min(expected.len())).find(|&f| actual[f] != expected[f]) {
        return Some(format!(
            "frame {frame} is {:?}, not {:?}",
            actual[frame], expected[frame]
        ));
    }
    (actual.len() != expected.len())
        .then(|| format!("{} frames, not {}", actual.len(), expected.len()))
}

#[test]
fn m3_ac_01_a_pattern_mixdown_before_the_tail_equals_one_pass_of_the_offline_render() {
    let (open, sources, pads, pattern) = swung_seven_eight();
    let folder = tempfile::tempdir().expect("a temporary folder");
    let current = &open.project().patterns()[0];

    let path = export_mixdown(
        open.project(),
        &sources,
        Exported::Pattern(current),
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Mixdown");

    assert_eq!(path, folder.path().join("Pattern 1.wav"));
    let file = read_float(&path);
    // One bar of 7/8 is 3.5 quarter notes, which last 3.5 × 60 / 93.7 s at 93.7 BPM:
    // 107 577.37 frames at 48 kHz, so the pass ends at frame 107 577.
    let pass = 107_577;
    assert!(file.len() > pass, "a tail follows the pass");
    let tempo = engine::ProjectTempo::from_tenths(937).expect("93.7 BPM");
    let oracle = engine::render_pattern_offline(render_settings(pass), &pads, &pattern, tempo, &[])
        .expect("rates match")
        .audio;
    assert_eq!(first_difference(&file[..pass], oracle.frames()), None);
}

/// A Project whose Pad A1, a One-shot Pad with default Pad Settings, holds the whole of
/// `chop` and plays it at full velocity at `tick` of one bar of 4/4 at 120 BPM: a pass of
/// 96 000 frames at 48 kHz. With the Source's audio.
fn one_shot_at(chop: &[[f32; 2]], tick: u32) -> (OpenProject, SourceAudio) {
    let pad = TestPad {
        number: 1,
        chop: 0..chop.len(),
        settings: PadSettings::default(),
        engine: engine::PadSettings::default(),
    };
    let (open, sources, _) = project(chop, &[pad], Vec::new(), &[(1, tick, 127, 240)]);
    (open, sources)
}

/// The first Pattern of `open`, as an Export takes it.
fn first_pattern(open: &OpenProject) -> Exported<'_> {
    Exported::Pattern(&open.project().patterns()[0])
}

/// The Mixdown of `exported` of `open` with `sources`, as 32-bit float.
fn float_mixdown(
    open: &OpenProject,
    sources: &SourceAudio,
    exported: Exported<'_>,
) -> Vec<[f32; 2]> {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = export_mixdown(
        open.project(),
        sources,
        exported,
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Mixdown");
    read_float(&path)
}

/// `count` frames at `level` on both channels.
fn level(level: f32, count: usize) -> Vec<[f32; 2]> {
    vec![[level; 2]; count]
}

/// The frames at which the level of `frames`, the same on both channels, changes, each with
/// its new level, from silence.
fn level_changes(frames: &[[f32; 2]]) -> Vec<(usize, f32)> {
    let mut current = 0.0;
    frames
        .iter()
        .enumerate()
        .filter_map(|(frame, &[left, right])| {
            assert_eq!(
                left, right,
                "frame {frame} has the same level on both channels"
            );
            (std::mem::replace(&mut current, left) != left).then_some((frame, left))
        })
        .collect()
}

#[test]
fn m3_ac_02_the_tail_plays_the_end_of_the_pass_as_the_song_ends_by_itself() {
    let (open, sources, pads, pattern) = swung_seven_eight();

    let file = float_mixdown(&open, &sources, first_pattern(&open));

    // The pass ends at frame 107 577 (see M3-AC-01). From there A2, held past the end, and the
    // loop of A3 fade out over their release, and A4 plays to the end of its Chop.
    let tail = file.len() - 107_577;
    assert!(
        (4_800..=480_000).contains(&tail),
        "the tail lasts {tail} frames, from 100 ms to 10 s"
    );
    let tempo = engine::ProjectTempo::from_tenths(937).expect("93.7 BPM");
    let song = engine::Song {
        entries: vec![engine::SongEntry {
            pattern,
            repeats: engine::Repeats::new(1).expect("1 to 99"),
        }],
    };
    let play = engine::PadEvent::PlaySong {
        song,
        from: 0,
        tempo,
        at: engine::OutputFrame(0),
    };
    let oracle = engine::render_offline(render_settings(file.len()), &pads, &[play])
        .expect("rates match")
        .audio;
    assert_eq!(first_difference(&file, oracle.frames()), None);
    let quiet = 10_f32.powf(-90.0 / 20.0);
    let last = &file[file.len() - 4_800..];
    assert!(
        last.iter().flatten().all(|sample| sample.abs() < quiet),
        "the last 100 ms are below −90 dBFS"
    );
}

/// Half a second at 0.5, then silence for one frame less than 100 ms at 48 kHz, then 11 201
/// frames at 3.3e-5 and 8 000 at 3.0e-5. −90 dBFS is 3.162e-5: 3.3e-5 is above it and 3.0e-5
/// below.
fn fading_chop() -> Vec<[f32; 2]> {
    [
        level(0.5, 24_000),
        level(0.0, 4_799),
        level(3.3e-5, 11_201),
        level(3.0e-5, 8_000),
    ]
    .concat()
}

#[test]
fn m3_ac_02_the_tail_ends_once_the_output_stayed_below_minus_90_dbfs_for_100_ms() {
    // Beat 4 starts at 1.5 s, frame 72 000, so the Chop sounds 24 000 frames into the tail.
    let (open, sources) = one_shot_at(&fading_chop(), 2_880);

    let file = float_mixdown(&open, &sources, first_pattern(&open));

    assert_eq!(
        level_changes(&file),
        [
            (72_000, 0.5),
            (96_000, 0.0),
            (100_799, 3.3e-5),
            (112_000, 3.0e-5),
        ]
    );
    // Below −90 dBFS from frame 112 000, for 4 800 frames, while the Chop still sounds.
    assert_eq!(file.len(), 116_800);
}

#[test]
fn m3_ac_02_a_pass_that_ends_quiet_gets_a_tail_of_100_ms() {
    // The Chop ends 1 s before the pass does.
    let (open, sources) = one_shot_at(&level(0.5, 48_000), 0);

    let file = float_mixdown(&open, &sources, first_pattern(&open));

    assert_eq!(level_changes(&file), [(0, 0.5), (48_000, 0.0)]);
    assert_eq!(file.len(), 96_000 + 4_800);
}

#[test]
fn m3_ac_02_the_tail_lasts_at_most_10_s() {
    // The Chop lasts 15 s from the start of the pass, 13 s past its end.
    let (open, sources) = one_shot_at(&level(0.5, 720_000), 0);

    let file = float_mixdown(&open, &sources, first_pattern(&open));

    assert_eq!(level_changes(&file), [(0, 0.5)]);
    assert_eq!(file.len(), 96_000 + 480_000);
}

/// The Mixdown of `exported` of `open` with `sources` in `format`, an integer format of `bits`
/// bits: its samples, interleaved, after checking that it is stereo at 48 kHz.
fn int_mixdown(
    open: &OpenProject,
    sources: &SourceAudio,
    exported: Exported<'_>,
    format: WavFormat,
    bits: u16,
) -> Vec<i32> {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = export_mixdown(
        open.project(),
        sources,
        exported,
        RATE,
        format,
        folder.path(),
    )
    .expect("export the Mixdown");
    let mut reader = hound::WavReader::open(&path).expect("open the Mixdown");
    assert_eq!(
        reader.spec(),
        hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: bits,
            sample_format: hound::SampleFormat::Int,
        }
    );
    reader
        .samples()
        .collect::<Result<_, _>>()
        .expect("read the samples")
}

/// Half a second at 0.25, then half a second at 0.25 + 2^-16: a whole and a half step of a
/// 16-bit file.
fn dither_chop() -> Vec<[f32; 2]> {
    [level(0.25, 24_000), level(0.25 + 1.0 / 65_536.0, 24_000)].concat()
}

#[test]
fn m3_ac_05_a_16_bit_mixdown_has_tpdf_dither() {
    let (open, sources) = one_shot_at(&dither_chop(), 0);

    let samples = int_mixdown(&open, &sources, first_pattern(&open), WavFormat::Int16, 16);

    // A step of a 16-bit file is 2^-15: 0.25 is 8 192 steps and 0.25 + 2^-16 is 8 192.5.
    assert_dithered(&samples[..48_000], 8_192.0);
    assert_dithered(&samples[48_000..96_000], 8_192.5);
}

/// Checks that `samples`, of a level of `level` steps of their integer format, are dithered
/// with TPDF dither: rounded after triangular dither of up to one step either way, they are
/// off by at most 1.5 steps, by 0 on average and with a variance of 1/4 step², whatever the
/// level. Without dither they would all be the same; with rectangular dither, those of a
/// whole step would too.
fn assert_dithered(samples: &[i32], level: f64) {
    let errors: Vec<f64> = samples.iter().map(|&s| f64::from(s) - level).collect();
    let count = errors.len() as f64;
    let mean = errors.iter().sum::<f64>() / count;
    let variance = errors.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / count;
    assert!(
        errors.iter().all(|error| error.abs() <= 1.5),
        "at {level} steps, every sample is within 1.5 steps"
    );
    assert!(
        mean.abs() < 0.02,
        "at {level} steps, the mean error is {mean}"
    );
    assert!(
        (0.23..0.27).contains(&variance),
        "at {level} steps, the error's variance is {variance}"
    );
}

#[test]
fn m3_ac_05_24_bit_and_float_mixdowns_are_not_dithered() {
    let (open, sources) = one_shot_at(&dither_chop(), 0);

    let samples = int_mixdown(&open, &sources, first_pattern(&open), WavFormat::Int24, 24);
    let floats = float_mixdown(&open, &sources, first_pattern(&open));

    // A step of a 24-bit file is 2^-23: 0.25 is 2 097 152 steps and 0.25 + 2^-16 is
    // 2 097 280. The pass of 96 000 frames ends quiet, so 4 800 frames of tail follow.
    let expected = [
        vec![2_097_152; 48_000],
        vec![2_097_280; 48_000],
        vec![0; 105_600],
    ]
    .concat();
    let difference = samples.iter().zip(&expected).position(|(s, e)| s != e);
    assert_eq!(difference, None, "the first sample that differs");
    assert_eq!(samples.len(), expected.len());
    assert_eq!(
        level_changes(&floats),
        [(0, 0.25), (24_000, 0.25 + 1.0 / 65_536.0), (48_000, 0.0)]
    );
    assert_eq!(floats.len(), 100_800);
}

#[test]
fn issue_173_a_mixdown_is_named_after_its_pattern_in_the_chosen_folder() {
    let (mut open, sources) = one_shot_at(&level(0.5, 4_800), 0);
    let pattern = open.project().patterns()[0].id;
    let folder = tempfile::tempdir().expect("a temporary folder");
    // A slash would name a folder, Finder shows a colon as a slash and hides a file whose name
    // starts with a dot, and a path can't hold a NUL. A file name holds at most 255 bytes: 83
    // of these characters of 3 bytes each, and `.wav`.
    let long = "音".repeat(90);
    for (name, file) in [
        (
            "Verse/Chorus: B".to_owned(),
            "Verse-Chorus- B.wav".to_owned(),
        ),
        ("  ".to_owned(), "Pattern.wav".to_owned()),
        ("Take\u{0}2".to_owned(), "Take-2.wav".to_owned()),
        (". .Intro".to_owned(), "Intro.wav".to_owned()),
        (long, format!("{}.wav", "音".repeat(83))),
    ] {
        open.apply(Edit::RenamePattern { pattern, name })
            .expect("rename the Pattern");
        let current = &open.project().patterns()[0];

        let path = export_mixdown(
            open.project(),
            &sources,
            Exported::Pattern(current),
            RATE,
            WavFormat::default(),
            folder.path(),
        )
        .expect("export the Mixdown");

        assert_eq!(path, folder.path().join(&file));
        assert!(path.is_file(), "{file} is written");
    }
}

#[test]
fn m3_ac_03_a_song_mixdown_before_the_tail_lasts_its_entries_times_their_repeats() {
    let pad = TestPad {
        number: 1,
        chop: 0..2_400,
        settings: PadSettings::default(),
        engine: engine::PadSettings::default(),
    };
    let tempo = Edit::SetProjectTempo(ProjectTempo::from_tenths(937).expect("93.7 BPM"));
    let hits = [(1, 0, 127, 240)];
    let (mut open, sources, _) = project(&level(0.5, 2_400), &[pad], vec![tempo], &hits);
    let first = open.project().patterns()[0].id;
    set_meter(&mut open, first, TimeSignature::SevenEight, 2);
    let second = add_pattern(&mut open, TimeSignature::FourFour, 1, &hits);
    set_song(&mut open, &[(first, 2), (second, 3)]);
    let folder = tempfile::tempdir().expect("a temporary folder");

    let path = export_mixdown(
        open.project(),
        &sources,
        Exported::Song,
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Mixdown");

    assert_eq!(path, folder.path().join("Song.wav"));
    let file = read_float(&path);
    // A quarter note lasts 60 / 93.7 s, 30 736.39 frames at 48 kHz. Two bars of 7/8 are 7
    // quarter notes and one bar of 4/4 is 4: the passes start after 0, 7, 14, 18 and 22 quarter
    // notes, A1 sounding for 2 400 frames at the start of each, and the Song ends after 26.
    let starts = [0.0, 215_154.75, 430_309.50, 553_255.07, 676_200.64];
    let changes = level_changes(&file);
    assert_eq!(
        changes.len(),
        2 * starts.len(),
        "A1 sounds once a pass: {changes:?}"
    );
    for (change, start) in changes.chunks(2).zip(starts) {
        let (onset, level) = change[0];
        assert!(
            level == 0.5 && (onset as f64 - start).abs() <= 1.0,
            "A1 sounds at frame {onset}, not {start}"
        );
        assert_eq!(change[1], (onset + 2_400, 0.0));
    }
    // The Song ends quiet, so the tail is the 100 ms of quiet that ends it (M3-AC-02).
    let song = file.len() - 4_800;
    assert!(
        (song as f64 - 799_146.21).abs() <= 1.0,
        "the Song lasts {song} frames, not 799 146.21"
    );
}

/// A Project at 120 BPM whose Pad A1, a One-shot Pad with default Pad Settings, holds the whole
/// of `chop`, and whose Song plays one bar of 4/4 twice, then one bar of 3/4: passes of 96 000,
/// 96 000 and 72 000 frames at 48 kHz, 264 000 in all. A1 plays at full velocity at the ticks
/// `four_four` of the 4/4 Pattern and `three_four` of the 3/4 Pattern. With the Source's audio.
fn one_shot_song(
    chop: &[[f32; 2]],
    four_four: &[u32],
    three_four: &[u32],
) -> (OpenProject, SourceAudio) {
    let pad = TestPad {
        number: 1,
        chop: 0..chop.len(),
        settings: PadSettings::default(),
        engine: engine::PadSettings::default(),
    };
    let hits =
        |ticks: &[u32]| -> Vec<TestHit> { ticks.iter().map(|&tick| (1, tick, 127, 240)).collect() };
    let (mut open, sources, _) = project(chop, &[pad], Vec::new(), &hits(four_four));
    let first = open.project().patterns()[0].id;
    let second = add_pattern(&mut open, TimeSignature::ThreeFour, 1, &hits(three_four));
    set_song(&mut open, &[(first, 2), (second, 1)]);
    (open, sources)
}

#[test]
fn m3_ac_02_a_song_mixdown_plays_on_after_its_last_entry_as_the_song_ends_by_itself() {
    let (mut open, sources, pads, seven_eight) = swung_seven_eight();
    let first = open.project().patterns()[0].id;
    // Two bars of 3/4 with Swing 58 % at 1/16, where A2 is held to the end.
    let hits = [
        (1, 0, 100, 240),
        (4, 1_680, 90, 240),
        (2, 4_320, 120, 1_440),
    ];
    let second = add_pattern(&mut open, TimeSignature::ThreeFour, 2, &hits);
    let swing = Swing {
        amount: SwingAmount::new(58).expect("50 to 75"),
        resolution: SwingResolution::Sixteenth,
    };
    open.apply(Edit::SetSwing {
        pattern: second,
        swing,
    })
    .expect("set Swing");
    set_song(&mut open, &[(first, 2), (second, 1), (first, 1)]);

    let file = float_mixdown(&open, &sources, Exported::Song);

    // The Song lasts 3.5 + 3.5 + 6 + 3.5 = 16.5 quarter notes, 507 150.48 frames at 93.7 BPM.
    // From its end A2, held past it, and the loop of A3 fade out over their release, and A4
    // plays to the end of its Chop.
    let tail = file.len() - 507_150;
    assert!(
        (4_800..=480_000).contains(&tail),
        "the tail lasts {tail} frames, from 100 ms to 10 s"
    );
    let bars = engine::Bars::new(2).expect("1 to 4");
    let three_four =
        engine::Pattern::new(bars, engine::TimeSignature::ThreeFour, engine_hits(&hits))
            .expect("the Hits fit")
            .with_swing(engine::Swing {
                amount: engine::SwingAmount::new(58).expect("50 to 75"),
                resolution: engine::SwingResolution::Sixteenth,
            });
    let entry = |pattern: &engine::Pattern, repeats| engine::SongEntry {
        pattern: pattern.clone(),
        repeats: engine::Repeats::new(repeats).expect("1 to 99"),
    };
    let song = engine::Song {
        entries: vec![
            entry(&seven_eight, 2),
            entry(&three_four, 1),
            entry(&seven_eight, 1),
        ],
    };
    let play = engine::PadEvent::PlaySong {
        song,
        from: 0,
        tempo: engine::ProjectTempo::from_tenths(937).expect("93.7 BPM"),
        at: engine::OutputFrame(0),
    };
    let oracle = engine::render_offline(render_settings(file.len()), &pads, &[play])
        .expect("rates match")
        .audio;
    assert_eq!(first_difference(&file, oracle.frames()), None);
    let quiet = 10_f32.powf(-90.0 / 20.0);
    let last = &file[file.len() - 4_800..];
    assert!(
        last.iter().flatten().all(|sample| sample.abs() < quiet),
        "the last 100 ms are below −90 dBFS"
    );
}

#[test]
fn m3_ac_02_a_song_mixdown_tail_ends_once_the_output_stayed_below_minus_90_dbfs_for_100_ms() {
    // Beat 3 of the 3/4 Pattern starts at frame 192 000 + 48 000, so the Chop sounds 24 000
    // frames into the tail, which starts at the end of the Song, frame 264 000.
    let (open, sources) = one_shot_song(&fading_chop(), &[], &[1_920]);

    let file = float_mixdown(&open, &sources, Exported::Song);

    assert_eq!(
        level_changes(&file),
        [
            (240_000, 0.5),
            (264_000, 0.0),
            (268_799, 3.3e-5),
            (280_000, 3.0e-5),
        ]
    );
    // Below −90 dBFS from frame 280 000, for 4 800 frames, while the Chop still sounds.
    assert_eq!(file.len(), 284_800);
}

#[test]
fn m3_ac_02_a_song_mixdown_tail_lasts_at_most_10_s() {
    // The Chop starts with the 3/4 Pattern, at frame 192 000, and lasts 12 s, 10.5 s past the
    // end of the Song.
    let (open, sources) = one_shot_song(&level(0.5, 576_000), &[], &[0]);

    let file = float_mixdown(&open, &sources, Exported::Song);

    assert_eq!(level_changes(&file), [(192_000, 0.5)]);
    assert_eq!(file.len(), 264_000 + 480_000);
}

#[test]
fn m3_ac_05_a_16_bit_song_mixdown_has_tpdf_dither() {
    // A1 plays at the start of each of the three passes, at frames 0, 96 000 and 192 000.
    let (open, sources) = one_shot_song(&dither_chop(), &[0], &[0]);

    let samples = int_mixdown(&open, &sources, Exported::Song, WavFormat::Int16, 16);

    // A step of a 16-bit file is 2^-15: 0.25 is 8 192 steps and 0.25 + 2^-16 is 8 192.5. Two
    // samples a frame.
    for pass in [0, 192_000, 384_000] {
        assert_dithered(&samples[pass..pass + 48_000], 8_192.0);
        assert_dithered(&samples[pass + 48_000..pass + 96_000], 8_192.5);
    }
}

#[test]
fn m3_ac_05_24_bit_and_float_song_mixdowns_are_not_dithered() {
    let (open, sources) = one_shot_song(&dither_chop(), &[0], &[0]);

    let samples = int_mixdown(&open, &sources, Exported::Song, WavFormat::Int24, 24);
    let floats = float_mixdown(&open, &sources, Exported::Song);

    // A step of a 24-bit file is 2^-23: 0.25 is 2 097 152 steps and 0.25 + 2^-16 is
    // 2 097 280. A1 sounds for 48 000 frames at the start of each pass, two samples a frame,
    // and the Song of 264 000 frames ends quiet, so 4 800 frames of tail follow.
    let pass = |frames: usize| {
        [
            vec![2_097_152; 48_000],
            vec![2_097_280; 48_000],
            vec![0; 2 * (frames - 48_000)],
        ]
        .concat()
    };
    let expected = [pass(96_000), pass(96_000), pass(72_000), vec![0; 9_600]].concat();
    let difference = samples.iter().zip(&expected).position(|(s, e)| s != e);
    assert_eq!(difference, None, "the first sample that differs");
    assert_eq!(samples.len(), expected.len());
    let higher = 0.25 + 1.0 / 65_536.0;
    assert_eq!(
        level_changes(&floats),
        [
            (0, 0.25),
            (24_000, higher),
            (48_000, 0.0),
            (96_000, 0.25),
            (120_000, higher),
            (144_000, 0.0),
            (192_000, 0.25),
            (216_000, higher),
            (240_000, 0.0),
        ]
    );
    assert_eq!(floats.len(), 268_800);
}

#[test]
fn issue_174_a_song_mixdown_longer_than_a_wav_file_holds_is_refused() {
    let (mut open, sources) = one_shot_at(&level(0.5, 4_800), 0);
    let pattern = open.project().patterns()[0].id;
    let tempo = ProjectTempo::from_tenths(400).expect("40 BPM");
    open.apply(Edit::SetProjectTempo(tempo))
        .expect("set the tempo");
    set_meter(&mut open, pattern, TimeSignature::FiveFour, 4);
    set_song(&mut open, &[(pattern, 99); 4]);
    let folder = tempfile::tempdir().expect("a temporary folder");

    // Four bars of 5/4 at 40 BPM last 20 × 1.5 s = 30 s, so four entries of 99 repeats last
    // 11 880 s: 570 240 000 frames at 48 kHz, 4 561 920 000 bytes of 32-bit float stereo. The
    // sizes in a WAV file's header are 32-bit, so it holds less than 4 GiB, 4 294 967 296 bytes.
    let error = export_mixdown(
        open.project(),
        &sources,
        Exported::Song,
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect_err("the Mixdown is refused");

    assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    let files = std::fs::read_dir(folder.path()).expect("read the folder");
    assert_eq!(files.count(), 0, "no file is written");
}

#[test]
fn issue_174_an_empty_song_is_not_exported_as_a_mixdown() {
    let (open, sources) = one_shot_at(&level(0.5, 4_800), 0);
    assert_eq!(open.project().song(), [], "a new Project's Song is empty");
    let folder = tempfile::tempdir().expect("a temporary folder");

    let error = export_mixdown(
        open.project(),
        &sources,
        Exported::Song,
        RATE,
        WavFormat::default(),
        folder.path(),
    )
    .expect_err("the Mixdown is refused");

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    let files = std::fs::read_dir(folder.path()).expect("read the folder");
    assert_eq!(files.count(), 0, "no file is written");
}
