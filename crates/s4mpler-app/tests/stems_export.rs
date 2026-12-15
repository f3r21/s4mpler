//! Seam 3 of ADR-0010: the Stems Export of the current Pattern and of the Song, read back as WAV
//! files and compared with the engine's offline render of the Mixdown (seam 1), their oracle,
//! and with levels worked out by hand.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use s4mpler_app::{Exported, SourceAudio, export_stems};
use s4mpler_engine::{self as engine, SampleRate, StereoBuffer};
use s4mpler_media::WavFormat;
use s4mpler_project::{
    Attack, Bank, Bars, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, Filter,
    FilterType, Hit, OpenProject, PadId, PadSettings, Pan, PatternId, Project, ProjectTempo,
    Release, Repeats, Resonance, Semitones, SongEntry, Source, SourceFrames, SourceId, Swing,
    SwingAmount, SwingResolution, Ticks, TimeSignature, TriggerMode, Velocity, VoiceMode, Volume,
};

const RATE: SampleRate = SampleRate::from_hz(48_000);

/// A Pad of the tests: which Pad, the frames of the Source its Chop holds, and its Pad Settings
/// as the Project keeps them and as the engine plays them.
struct TestPad {
    pad: PadId,
    chop: Range<usize>,
    settings: PadSettings,
    engine: engine::PadSettings,
}

impl TestPad {
    /// `pad` holding the frames `chop` of the Source, with default Pad Settings.
    fn new(pad: PadId, chop: Range<usize>) -> Self {
        Self {
            pad,
            chop,
            settings: PadSettings::default(),
            engine: engine::PadSettings::default(),
        }
    }
}

/// A Hit of the tests: the Pad, the tick, the velocity and the length.
type TestHit = (PadId, u32, u8, u32);

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pads 1 to 16")
}

/// The engine's id of the Project's Pad `pad`.
fn engine_pad(pad: PadId) -> engine::PadId {
    let bank = match pad.bank() {
        Bank::A => engine::Bank::A,
        Bank::B => engine::Bank::B,
        Bank::C => engine::Bank::C,
        Bank::D => engine::Bank::D,
    };
    engine::PadId::new(bank, pad.number()).expect("Pads 1 to 16")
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
            selected: pad.pad,
            bank: pad.pad.bank(),
        });
        all.push(Edit::SetPadSettings {
            pad: pad.pad,
            settings: pad.settings,
        });
        let engine_pad = &mut engine_pads[engine_pad(pad.pad)];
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
    for &(pad, tick, velocity, length) in hits {
        let hit = Hit {
            tick: Ticks(tick),
            pad,
            velocity: Velocity::new(velocity).expect("1 to 127"),
            length: Ticks(length),
        };
        open.apply(Edit::AddHit { pattern, hit })
            .expect("the Hit fits the Pattern");
    }
}

/// Adds to `open` a Pattern of one bar of 4/4 that holds `hits`, and returns its id.
fn add_pattern(open: &mut OpenProject, hits: &[TestHit]) -> PatternId {
    open.apply(Edit::CreatePattern).expect("room for a Pattern");
    let pattern = open.project().patterns().last().expect("a Pattern").id;
    add_hits(open, pattern, hits);
    pattern
}

/// `count` frames at `level` on both channels.
fn level(level: f32, count: usize) -> Vec<[f32; 2]> {
    vec![[level; 2]; count]
}

/// The paths of the Stems `names` in `folder`.
fn paths(folder: &Path, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| folder.join(name)).collect()
}

/// The names of the files in `folder`, sorted.
fn file_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("read the folder")
        .map(|entry| {
            let entry = entry.expect("read a folder entry");
            entry.file_name().into_string().expect("a UTF-8 name")
        })
        .collect();
    names.sort();
    names
}

/// The frames of the 32-bit float WAV file at `path`, after checking that it is stereo at
/// 48 kHz.
fn read_float(path: &Path) -> Vec<[f32; 2]> {
    let mut reader = hound::WavReader::open(path).expect("open the Stem");
    assert_eq!(
        reader.spec(),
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

/// Checks that every frame of `frames` in `range` is at `level` on both channels.
fn assert_level(frames: &[[f32; 2]], range: Range<usize>, level: f32, stem: &str) {
    let off = range.clone().find(|&frame| frames[frame] != [level; 2]);
    assert_eq!(
        off.map(|frame| (frame, frames[frame])),
        None,
        "{stem} is at {level} over frames {range:?}"
    );
}

#[test]
fn m3_ac_04_pattern_stems_keep_the_choke_groups_and_voice_stealing_of_the_mixdown() {
    // One bar of 4/4 at 120 BPM lasts 96 000 frames at 48 kHz: a tick is 25 frames.
    let (a1, a2, a3, a12, b5) = (
        pad(Bank::A, 1),
        pad(Bank::A, 2),
        pad(Bank::A, 3),
        pad(Bank::A, 12),
        pad(Bank::B, 5),
    );
    let source = [
        level(0.5, 96_000),
        level(0.25, 4_800),
        level(0.5, 96_000),
        level(0.01, 4_800),
        level(0.125, 4_800),
    ]
    .concat();
    let choked = |pad, chop| TestPad {
        settings: PadSettings {
            choke_group: ChokeGroup::new(1).expect("1 to 8"),
            ..PadSettings::default()
        },
        engine: engine::PadSettings {
            choke_group: engine::ChokeGroup::new(1),
            ..engine::PadSettings::default()
        },
        ..TestPad::new(pad, chop)
    };
    let pads = [
        choked(a1, 0..96_000),
        choked(a3, 96_000..100_800),
        TestPad::new(a12, 100_800..196_800),
        TestPad {
            settings: PadSettings {
                voice_mode: VoiceMode::Poly,
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                voice_mode: engine::VoiceMode::Poly,
                ..engine::PadSettings::default()
            },
            ..TestPad::new(b5, 196_800..201_600)
        },
        TestPad::new(a2, 201_600..206_400),
    ];
    // A3 chokes A1 at frame 24 000. A12 starts at frame 48 000, then B5 starts a Voice every
    // tick: its 64th Hit, at frame 49 600, is the 65th Voice and steals A12, the oldest.
    let mut hits = vec![
        (a1, 0, 127, 240),
        (a3, 960, 127, 240),
        (a12, 1_920, 127, 240),
    ];
    hits.extend((1_921..=1_984).map(|tick| (b5, tick, 127, 240)));
    let (mut open, sources, _) = project(&source, &pads, Vec::new(), &hits);
    // A2 has Hits only in a Pattern that is not exported.
    add_pattern(&mut open, &[(a2, 0, 127, 240)]);
    let folder = tempfile::tempdir().expect("a temporary folder");

    let stems = export_stems(
        open.project(),
        &sources,
        Exported::Pattern(&open.project().patterns()[0]),
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Stems");

    let names = [
        "A01-chop-01.wav",
        "A03-chop-03.wav",
        "A12-chop-12.wav",
        "B05-chop-05.wav",
    ];
    assert_eq!(stems, paths(folder.path(), &names));
    assert_eq!(file_names(folder.path()), names);
    let [a1, a3, a12, b5] = names.map(|name| read_float(&folder.path().join(name)));
    // Every Voice has ended long before the pass does, so the Mixdown's tail is its 100 ms of
    // quiet.
    for stem in [&a1, &a3, &a12, &b5] {
        assert_eq!(stem.len(), 96_000 + 4_800);
    }
    // A Voice that is stopped fades out over 2 ms, 96 frames.
    assert_level(&a1, 0..24_000, 0.5, "A1");
    assert_level(&a1, 24_096..100_800, 0.0, "A1");
    assert_level(&a3, 0..24_000, 0.0, "A3");
    assert_level(&a3, 24_000..28_800, 0.25, "A3");
    assert_level(&a3, 28_800..100_800, 0.0, "A3");
    assert_level(&a12, 0..48_000, 0.0, "A12");
    assert_level(&a12, 48_000..49_600, 0.5, "A12");
    assert_level(&a12, 49_696..100_800, 0.0, "A12");
    // B5's Voices start from frame 48 025 on, and its last one ends at frame 54 400.
    assert_level(&b5, 0..48_025, 0.0, "B5");
    assert!(b5[48_025][0] > 0.0, "B5 sounds from its first Hit");
    assert_level(&b5, 54_400..100_800, 0.0, "B5");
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

/// `hits` as the engine plays them.
fn engine_hits(hits: &[TestHit]) -> Vec<engine::Hit> {
    hits.iter()
        .map(|&(pad, tick, velocity, length)| engine::Hit {
            tick: engine::Tick(tick),
            pad: engine_pad(pad),
            velocity: engine::Velocity::new(velocity).expect("1 to 127"),
            length: engine::TickCount(length),
        })
        .collect()
}

/// A Pattern of `bars` bars of `time_signature` with `hits` and `swing`, as the engine plays it.
fn engine_pattern(
    bars: u8,
    time_signature: engine::TimeSignature,
    hits: &[TestHit],
    swing: (u8, engine::SwingResolution),
) -> engine::Pattern {
    let bars = engine::Bars::new(bars).expect("1 to 4");
    engine::Pattern::new(bars, time_signature, engine_hits(hits))
        .expect("the Hits fit")
        .with_swing(engine::Swing {
            amount: engine::SwingAmount::new(swing.0).expect("50 to 75"),
            resolution: swing.1,
        })
}

#[test]
fn m3_ac_04_song_stems_sum_to_the_mixdown() {
    let (a1, a2, a3, a4, b9) = (
        pad(Bank::A, 1),
        pad(Bank::A, 2),
        pad(Bank::A, 3),
        pad(Bank::A, 4),
        pad(Bank::B, 9),
    );
    // A One-shot Pad in Choke Group 1, a tuned and panned Gate Pad, a looping, filtered One-shot
    // Pad in the same Choke Group, a reversed Poly Pad, and a high-passed Poly Pad with an attack
    // that plays only in the second Pattern.
    let pads = [
        TestPad {
            settings: PadSettings {
                volume: Volume::new(-3.0).expect("in range"),
                choke_group: ChokeGroup::new(1).expect("in range"),
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                volume: -3.0,
                choke_group: engine::ChokeGroup::new(1),
                ..engine::PadSettings::default()
            },
            ..TestPad::new(a1, 0..9_600)
        },
        TestPad {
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
            ..TestPad::new(a2, 9_600..57_600)
        },
        TestPad {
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
                choke_group: engine::ChokeGroup::new(1),
                ..engine::PadSettings::default()
            },
            ..TestPad::new(a3, 57_600..62_400)
        },
        TestPad {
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
            ..TestPad::new(a4, 62_400..72_000)
        },
        TestPad {
            settings: PadSettings {
                attack: Attack::new(0.05).expect("in range"),
                voice_mode: VoiceMode::Poly,
                filter: Filter {
                    filter_type: FilterType::HighPass,
                    cutoff: Cutoff::new(500.0).expect("in range"),
                    resonance: Resonance::new(0.0).expect("in range"),
                },
                ..PadSettings::default()
            },
            engine: engine::PadSettings {
                attack: Duration::from_millis(50),
                voice_mode: engine::VoiceMode::Poly,
                filter: engine::Filter {
                    filter_type: engine::FilterType::HighPass,
                    cutoff: 500.0,
                    resonance: 0.0,
                },
                ..engine::PadSettings::default()
            },
            ..TestPad::new(b9, 30_000..40_000)
        },
    ];
    // One bar of 7/8 with Swing 62 % at 1/8. A2's second Hit is held past the Pattern's end,
    // A3 loops until A1 chokes it, and A4's second Hit plays out over the next pass.
    let seven_eight = [
        (a1, 0, 127, 240),
        (a1, 1_440, 90, 240),
        (a3, 480, 100, 240),
        (a3, 3_120, 110, 240),
        (a2, 960, 110, 1_200),
        (a2, 2_880, 80, 960),
        (a4, 2_400, 70, 240),
        (a4, 3_240, 120, 240),
    ];
    // Two bars of 3/4 with Swing 58 % at 1/16, where A2 is held to the end.
    let three_four = [
        (a1, 0, 100, 240),
        (b9, 1_680, 90, 240),
        (b9, 2_400, 127, 240),
        (a2, 4_320, 120, 1_440),
    ];
    let tempo = Edit::SetProjectTempo(ProjectTempo::from_tenths(937).expect("93.7 BPM"));
    let (mut open, sources, engine_pads) = project(&tones(), &pads, vec![tempo], &seven_eight);
    let first = open.project().patterns()[0].id;
    set_pattern(
        &mut open,
        first,
        TimeSignature::SevenEight,
        1,
        (62, SwingResolution::Eighth),
    );
    let second = add_pattern(&mut open, &[]);
    set_pattern(
        &mut open,
        second,
        TimeSignature::ThreeFour,
        2,
        (58, SwingResolution::Sixteenth),
    );
    add_hits(&mut open, second, &three_four);
    for (pattern, repeats) in [(first, 2), (second, 1), (first, 1)] {
        let repeats = Repeats::new(repeats).expect("1 to 99");
        open.apply(Edit::AddSongEntry(SongEntry { pattern, repeats }))
            .expect("room for a Song Entry");
    }
    let folder = tempfile::tempdir().expect("a temporary folder");

    let stems = export_stems(
        open.project(),
        &sources,
        Exported::Song,
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Stems");

    let names = [
        "A01-chop-01.wav",
        "A02-chop-02.wav",
        "A03-chop-03.wav",
        "A04-chop-04.wav",
        "B09-chop-09.wav",
    ];
    assert_eq!(stems, paths(folder.path(), &names));
    assert_eq!(file_names(folder.path()), names);
    let seven_eight = engine_pattern(
        1,
        engine::TimeSignature::SevenEight,
        &seven_eight,
        (62, engine::SwingResolution::Eighth),
    );
    let three_four = engine_pattern(
        2,
        engine::TimeSignature::ThreeFour,
        &three_four,
        (58, engine::SwingResolution::Sixteenth),
    );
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
    let tempo = engine::ProjectTempo::from_tenths(937).expect("93.7 BPM");
    let mixdown = engine::render_mixdown(RATE, &engine_pads, song, tempo).expect("rates match");
    let mixdown = mixdown.frames();
    // The Song lasts 507 150 frames (see the Mixdown's tests), and a tail follows.
    assert!(mixdown.len() > 507_150 + 4_800, "a tail follows the Song");
    let mut sum = vec![[0.0_f32; 2]; mixdown.len()];
    for name in names {
        let stem = read_float(&folder.path().join(name));
        assert_eq!(
            stem.len(),
            mixdown.len(),
            "{name} is as long as the Mixdown"
        );
        assert!(
            stem.iter().flatten().any(|&sample| sample != 0.0),
            "{name} sounds"
        );
        for (sum, frame) in sum.iter_mut().zip(stem) {
            sum[0] += frame[0];
            sum[1] += frame[1];
        }
    }
    let difference = sum
        .iter()
        .zip(mixdown)
        .flat_map(|(sum, mixdown)| [sum[0] - mixdown[0], sum[1] - mixdown[1]])
        .fold(0.0_f32, |max, difference| max.max(difference.abs()));
    assert!(
        difference <= 1e-5,
        "the Stems sum to the Mixdown within {difference}"
    );
}

/// Gives `pattern` of `open` `bars` bars of `time_signature` and Swing of `swing`: an amount
/// and a resolution.
fn set_pattern(
    open: &mut OpenProject,
    pattern: PatternId,
    time_signature: TimeSignature,
    bars: u8,
    swing: (u8, SwingResolution),
) {
    let swing = Swing {
        amount: SwingAmount::new(swing.0).expect("50 to 75"),
        resolution: swing.1,
    };
    for edit in [
        Edit::SetTimeSignature {
            pattern,
            time_signature,
        },
        Edit::SetPatternBars {
            pattern,
            bars: Bars::new(bars).expect("1 to 4"),
        },
        Edit::SetSwing { pattern, swing },
    ] {
        open.apply(edit).expect("set the Pattern");
    }
}

/// Half a second at 0.25, then half a second at 0.25 + 2^-16: a whole and a half step of a
/// 16-bit file.
fn dither_chop() -> Vec<[f32; 2]> {
    [level(0.25, 24_000), level(0.25 + 1.0 / 65_536.0, 24_000)].concat()
}

/// A Project whose Pads A1 and B16, One-shot Pads with default Pad Settings, each hold a Chop of
/// [`dither_chop`] and play it at full velocity in one bar of 4/4 at 120 BPM, a pass of 96 000
/// frames at 48 kHz: A1 from frame 0 and B16 from frame 48 000, beat 3. With the Source's audio.
fn dither_project() -> (OpenProject, SourceAudio) {
    let (a1, b16) = (pad(Bank::A, 1), pad(Bank::B, 16));
    let pads = [
        TestPad::new(a1, 0..48_000),
        TestPad::new(b16, 48_000..96_000),
    ];
    let source = [dither_chop(), dither_chop()].concat();
    let hits = [(a1, 0, 127, 240), (b16, 1_920, 127, 240)];
    let (open, sources, _) = project(&source, &pads, Vec::new(), &hits);
    (open, sources)
}

/// The Stems A1 and B16 of the first Pattern of `open` with `sources` in `format`, an integer
/// format of `bits` bits: the samples of each, interleaved, after checking that it is stereo at
/// 48 kHz.
fn int_stems(
    open: &OpenProject,
    sources: &SourceAudio,
    format: WavFormat,
    bits: u16,
) -> [Vec<i32>; 2] {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let stems = export_stems(
        open.project(),
        sources,
        Exported::Pattern(&open.project().patterns()[0]),
        RATE,
        format,
        folder.path(),
    )
    .expect("export the Stems");
    assert_eq!(
        stems,
        paths(folder.path(), &["A01-chop-01.wav", "B16-chop-16.wav"])
    );
    [&stems[0], &stems[1]].map(|path| {
        let mut reader = hound::WavReader::open(path).expect("open the Stem");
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
    })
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
fn m3_ac_05_16_bit_stems_have_tpdf_dither() {
    let (open, sources) = dither_project();

    let [a1, b16] = int_stems(&open, &sources, WavFormat::Int16, 16);

    // A step of a 16-bit file is 2^-15: 0.25 is 8 192 steps and 0.25 + 2^-16 is 8 192.5. Two
    // samples a frame; silence is dithered too.
    assert_dithered(&a1[..48_000], 8_192.0);
    assert_dithered(&a1[48_000..96_000], 8_192.5);
    assert_dithered(&a1[96_000..], 0.0);
    assert_dithered(&b16[..96_000], 0.0);
    assert_dithered(&b16[96_000..144_000], 8_192.0);
    assert_dithered(&b16[144_000..192_000], 8_192.5);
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
fn m3_ac_05_24_bit_and_float_stems_are_not_dithered() {
    let (open, sources) = dither_project();
    let folder = tempfile::tempdir().expect("a temporary folder");

    let [a1, b16] = int_stems(&open, &sources, WavFormat::Int24, 24);
    let floats = export_stems(
        open.project(),
        &sources,
        Exported::Pattern(&open.project().patterns()[0]),
        RATE,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Stems");

    // A step of a 24-bit file is 2^-23: 0.25 is 2 097 152 steps and 0.25 + 2^-16 is 2 097 280.
    // Two samples a frame. B16 ends with the pass, so every Stem lasts the pass and 4 800 frames
    // of quiet tail: 100 800 frames.
    let chop = [vec![2_097_152; 48_000], vec![2_097_280; 48_000]].concat();
    for (samples, expected, stem) in [
        (a1, [chop.clone(), vec![0; 105_600]].concat(), "A1"),
        (b16, [vec![0; 96_000], chop, vec![0; 9_600]].concat(), "B16"),
    ] {
        let difference = samples.iter().zip(&expected).position(|(s, e)| s != e);
        assert_eq!(difference, None, "the first sample of {stem} that differs");
        assert_eq!(samples.len(), expected.len(), "the samples of {stem}");
    }
    let higher = 0.25 + 1.0 / 65_536.0;
    let [a1, b16] = [&floats[0], &floats[1]].map(|path| read_float(path));
    assert_eq!(
        level_changes(&a1),
        [(0, 0.25), (24_000, higher), (48_000, 0.0)]
    );
    assert_eq!(a1.len(), 100_800);
    assert_eq!(
        level_changes(&b16),
        [(48_000, 0.25), (72_000, higher), (96_000, 0.0)]
    );
    assert_eq!(b16.len(), 100_800);
}

#[test]
fn issue_175_16_bit_stems_have_independent_dither() {
    let (open, sources) = dither_project();

    let [a1, b16] = int_stems(&open, &sources, WavFormat::Int16, 16);

    // Both Stems are silent through the tail, frames 96 000 to 100 800, so there their samples
    // are their dither alone. Each draws its own: two Stems summed add their dither as
    // independent noise, not as the same noise twice.
    let (a1, b16) = (&a1[192_000..], &b16[192_000..]);
    let mean = |samples: &[i32]| samples.iter().map(|&s| f64::from(s)).sum::<f64>() / 9_600.0;
    let (mean_a1, mean_b16) = (mean(a1), mean(b16));
    let (mut covariance, mut var_a1, mut var_b16) = (0.0, 0.0, 0.0);
    for (&a, &b) in a1.iter().zip(b16) {
        let (a, b) = (f64::from(a) - mean_a1, f64::from(b) - mean_b16);
        covariance += a * b;
        var_a1 += a * a;
        var_b16 += b * b;
    }
    let correlation = covariance / (var_a1 * var_b16).sqrt();
    assert!(
        correlation.abs() < 0.05,
        "the dither of A1 and B16 correlates by {correlation}"
    );
}
