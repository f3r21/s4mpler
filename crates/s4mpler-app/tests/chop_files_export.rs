//! Seam 3 of ADR-0010: the Chop Files Export of a Project, its WAV files read back and compared
//! with the generated Sources they were cut from, and its SFZ file parsed by an SFZ parser,
//! manguebyte-sampler, and compared region by region with hand-checked values.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use manguebyte_sampler as sfz;
use s4mpler_app::{SourceAudio, export_chop_files};
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_media::WavFormat;
use s4mpler_project::{
    Attack, Bank, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, Filter, FilterType,
    OpenProject, PadId, PadSettings, Pan, Project, Release, Resonance, Semitones, Source,
    SourceFrames, SourceId, TriggerMode, VoiceMode, Volume,
};

/// The name of the Project of the tests.
const NAME: &str = "Night Drive";

/// A Source of the tests: its rate, its channels and its frames, a mono Source's on both
/// channels, as the app holds them.
struct TestSource {
    rate: u32,
    channels: Channels,
    frames: Vec<[f32; 2]>,
}

/// A Chop of the tests: its Pad, the index of its Source in the Project, its frames in that
/// Source, and its Pad's Pad Settings.
struct TestChop {
    pad: PadId,
    source: usize,
    frames: Range<u64>,
    settings: PadSettings,
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pads 1 to 16")
}

/// A new Project with `sources` and `chops`, and the audio of its Sources.
fn project(sources: &[TestSource], chops: &[TestChop]) -> (OpenProject, SourceAudio) {
    let mut open = OpenProject::new(Project::new());
    let mut audio = HashMap::new();
    for (index, source) in sources.iter().enumerate() {
        let id = SourceId(index as u32);
        open.apply(Edit::AddSource(Source {
            id,
            file_name: format!("source-{index}.wav"),
            content_hash: ContentHash(format!("sha256:{index}")),
            sample_rate: source.rate,
            channels: source.channels,
            length: SourceFrames(source.frames.len() as u64),
        }))
        .expect("room for a Source");
        let rate = SampleRate::from_hz(source.rate);
        audio.insert(id, StereoBuffer::new(rate, source.frames.clone()));
    }
    for chop in chops {
        let edits = [
            Edit::CreateChop {
                chop: Chop {
                    source: SourceId(chop.source as u32),
                    start: SourceFrames(chop.frames.start),
                    end: SourceFrames(chop.frames.end),
                },
                selected: chop.pad,
                bank: chop.pad.bank(),
            },
            Edit::SetPadSettings {
                pad: chop.pad,
                settings: chop.settings,
            },
        ];
        for edit in edits {
            open.apply(edit).expect("the edit fits the Project");
        }
    }
    (open, audio)
}

/// The paths of the files `names` in `folder`.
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

/// The samples of the WAV file at `path`, interleaved, after checking that it has `channels`
/// channels at `rate` in `bits`-bit `format`.
fn read_wav<S: hound::Sample>(
    path: &Path,
    channels: u16,
    rate: u32,
    bits: u16,
    format: hound::SampleFormat,
) -> Vec<S> {
    let mut reader = hound::WavReader::open(path).expect("open the Chop File");
    assert_eq!(
        reader.spec(),
        hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: format,
        },
        "the format of {}",
        path.display()
    );
    reader
        .samples()
        .collect::<Result<_, _>>()
        .expect("read the samples")
}

/// `count` frames of two tones, a different one on each channel: no two frames alike.
fn stereo_tones(count: u32) -> Vec<[f32; 2]> {
    (0..count)
        .map(|frame| {
            let t = f64::from(frame);
            [
                (0.6 * (t * 0.0287).sin()) as f32,
                (0.4 * (t * 0.0431).cos()) as f32,
            ]
        })
        .collect()
}

/// `count` frames of a rising tone, the same on both channels, as the app holds a mono
/// Source.
fn mono_tone(count: u32) -> Vec<[f32; 2]> {
    (0..count)
        .map(|frame| {
            let t = f64::from(frame);
            let sample = (0.7 * (t * t * 1e-6).sin()) as f32;
            [sample, sample]
        })
        .collect()
}

#[test]
fn m3_ac_06_float_chop_files_hold_the_chops_frames_at_the_sources_rate_and_channels() {
    let sources = [
        TestSource {
            rate: 44_100,
            channels: Channels::Stereo,
            frames: stereo_tones(30_000),
        },
        TestSource {
            rate: 22_050,
            channels: Channels::Mono,
            frames: mono_tone(12_000),
        },
    ];
    // Pad Settings that would change the sound, none of which the Chop Files apply.
    let played = PadSettings {
        volume: Volume::new(-12.0).expect("in range"),
        pan: Pan::new(70).expect("in range"),
        semitones: Semitones::new(-5).expect("in range"),
        cents: Cents::new(40).expect("in range"),
        attack: Attack::new(0.5).expect("in range"),
        release: Release::new(1.0).expect("in range"),
        filter: Filter {
            filter_type: FilterType::LowPass,
            cutoff: Cutoff::new(300.0).expect("in range"),
            resonance: Resonance::new(80.0).expect("in range"),
        },
        reverse: true,
        looping: true,
        trigger_mode: TriggerMode::Gate,
        voice_mode: VoiceMode::Poly,
        choke_group: ChokeGroup::new(2).expect("in range"),
    };
    let chops = [
        TestChop {
            pad: pad(Bank::A, 1),
            source: 0,
            frames: 0..10_000,
            settings: PadSettings::default(),
        },
        TestChop {
            pad: pad(Bank::A, 7),
            source: 1,
            frames: 2_500..9_100,
            settings: played,
        },
        TestChop {
            pad: pad(Bank::C, 16),
            source: 0,
            frames: 17_321..30_000,
            settings: played,
        },
        TestChop {
            pad: pad(Bank::D, 10),
            source: 1,
            frames: 0..12_000,
            settings: PadSettings::default(),
        },
    ];
    let (open, audio) = project(&sources, &chops);
    let folder = tempfile::tempdir().expect("a temporary folder");

    let files = export_chop_files(
        open.project(),
        &audio,
        NAME,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Chop Files");

    let names = [
        "A01-chop-01.wav",
        "A07-chop-07.wav",
        "C16-chop-16.wav",
        "D10-chop-10.wav",
        "Night Drive.sfz",
    ];
    assert_eq!(files, paths(folder.path(), &names));
    assert_eq!(file_names(folder.path()), names);
    for (chop, name) in chops.iter().zip(names) {
        let source = &sources[chop.source];
        let range = chop.frames.start as usize..chop.frames.end as usize;
        let (channels, expected): (u16, Vec<f32>) = match source.channels {
            Channels::Mono => (1, source.frames[range].iter().map(|f| f[0]).collect()),
            Channels::Stereo => (2, source.frames[range].as_flattened().to_vec()),
        };
        let samples: Vec<f32> = read_wav(
            &folder.path().join(name),
            channels,
            source.rate,
            32,
            hound::SampleFormat::Float,
        );
        let differs = samples.iter().zip(&expected).position(|(s, e)| s != e);
        assert_eq!(differs, None, "the first sample of {name} that differs");
        assert_eq!(samples.len(), expected.len(), "the samples of {name}");
    }
}

/// 24 000 frames at 0.25, then 24 000 at 0.25 + 2^-16: a whole and a half step of a 16-bit
/// file.
fn dither_source() -> Vec<[f32; 2]> {
    let higher = 0.25 + 1.0 / 65_536.0;
    [vec![[0.25; 2]; 24_000], vec![[higher; 2]; 24_000]].concat()
}

/// A Project whose Pads A1 and B16 each hold a Chop of all of [`dither_source`]: A1's from a
/// stereo Source at 48 kHz, B16's from a mono one at 32 kHz. With the Sources' audio.
fn dither_project() -> (OpenProject, SourceAudio) {
    let sources = [
        TestSource {
            rate: 48_000,
            channels: Channels::Stereo,
            frames: dither_source(),
        },
        TestSource {
            rate: 32_000,
            channels: Channels::Mono,
            frames: dither_source(),
        },
    ];
    let chop = |pad, source| TestChop {
        pad,
        source,
        frames: 0..48_000,
        settings: PadSettings::default(),
    };
    project(
        &sources,
        &[chop(pad(Bank::A, 1), 0), chop(pad(Bank::B, 16), 1)],
    )
}

/// The Chop Files A1 and B16 of `open` with `sources` in `format`, an integer format of `bits`
/// bits: the samples of each, interleaved, after checking that A1's is stereo at 48 kHz and
/// B16's mono at 32 kHz.
fn int_chop_files(
    open: &OpenProject,
    sources: &SourceAudio,
    format: WavFormat,
    bits: u16,
) -> [Vec<i32>; 2] {
    let folder = tempfile::tempdir().expect("a temporary folder");
    export_chop_files(open.project(), sources, NAME, format, folder.path())
        .expect("export the Chop Files");
    let int = hound::SampleFormat::Int;
    [
        read_wav(&folder.path().join("A01-chop-01.wav"), 2, 48_000, bits, int),
        read_wav(&folder.path().join("B16-chop-16.wav"), 1, 32_000, bits, int),
    ]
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
fn m3_ac_05_16_bit_chop_files_have_tpdf_dither() {
    let (open, sources) = dither_project();

    let [a1, b16] = int_chop_files(&open, &sources, WavFormat::Int16, 16);

    // A step of a 16-bit file is 2^-15: 0.25 is 8 192 steps and 0.25 + 2^-16 is 8 192.5. A1's
    // file has two samples a frame, B16's one.
    assert_eq!((a1.len(), b16.len()), (96_000, 48_000));
    assert_dithered(&a1[..48_000], 8_192.0);
    assert_dithered(&a1[48_000..], 8_192.5);
    assert_dithered(&b16[..24_000], 8_192.0);
    assert_dithered(&b16[24_000..], 8_192.5);
}

#[test]
fn m3_ac_05_24_bit_and_float_chop_files_are_not_dithered() {
    let (open, sources) = dither_project();
    let folder = tempfile::tempdir().expect("a temporary folder");

    let [a1, b16] = int_chop_files(&open, &sources, WavFormat::Int24, 24);
    export_chop_files(
        open.project(),
        &sources,
        NAME,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Chop Files");

    // A step of a 24-bit file is 2^-23: 0.25 is 2 097 152 steps and 0.25 + 2^-16 is 2 097 280.
    let samples = |per_frame: usize| {
        [
            vec![2_097_152; 24_000 * per_frame],
            vec![2_097_280; 24_000 * per_frame],
        ]
        .concat()
    };
    assert!(a1 == samples(2), "A1's 24-bit samples are not dithered");
    assert!(b16 == samples(1), "B16's 24-bit samples are not dithered");
    let float = hound::SampleFormat::Float;
    let a1: Vec<f32> = read_wav(&folder.path().join("A01-chop-01.wav"), 2, 48_000, 32, float);
    let b16: Vec<f32> = read_wav(&folder.path().join("B16-chop-16.wav"), 1, 32_000, 32, float);
    let higher = 0.25 + 1.0 / 65_536.0;
    let levels = |per_frame: usize| {
        [
            vec![0.25; 24_000 * per_frame],
            vec![higher; 24_000 * per_frame],
        ]
        .concat()
    };
    assert!(a1 == levels(2), "A1's float samples are the Source's");
    assert!(b16 == levels(1), "B16's float samples are the Source's");
}

/// What the region of a Chop File says, as an SFZ player reads it.
#[derive(Debug, PartialEq)]
struct ExpectedRegion {
    sample: &'static str,
    /// `key`, which is also `pitch_keycenter`.
    key: i8,
    volume: f64,
    pan: f64,
    transpose: i32,
    tune: f64,
    attack: f64,
    release: f64,
    /// `fil_type`, `cutoff` and `resonance` in dB, for a Pad whose filter is on.
    filter: Option<(sfz::FilterType, f64, f64)>,
    loop_mode: sfz::LoopMode,
    /// The opcodes the parser does not play: `direction=reverse` for a reversed Pad.
    unknown: Vec<(String, String)>,
    /// `group` and `off_by`, for a Pad in a Choke Group.
    choke_group: Option<i64>,
    polyphony: Option<u32>,
}

impl ExpectedRegion {
    /// `region` as an [`ExpectedRegion`], with its resonance to the nearest 1/1000 dB.
    fn of(region: &sfz::Region) -> Self {
        let key = region.lokey;
        assert_eq!(region.hikey, key, "{} plays one key", region.sample);
        assert_eq!(
            region.pitch_keycenter,
            sfz::KeyCenter::Key(key as u8),
            "{} sounds unchanged on its key",
            region.sample
        );
        let filter = region.cutoff.map(|cutoff| {
            let fil_type = region.fil_type.expect("a filter of the SFZ format");
            (
                fil_type,
                cutoff,
                (region.resonance * 1_000.0).round() / 1_000.0,
            )
        });
        let choke_group = (region.group != 0).then_some(region.group);
        assert_eq!(
            region.off_by, choke_group,
            "{} is cut by its own Choke Group",
            region.sample
        );
        Self {
            sample: String::leak(region.sample.to_string()),
            key,
            volume: region.volume,
            pan: region.pan,
            transpose: region.transpose,
            tune: region.tune,
            attack: region.ampeg.attack,
            release: region.ampeg.release,
            filter,
            loop_mode: region.loop_mode.expect("a loop_mode"),
            unknown: region
                .unknown
                .iter()
                .map(|opcode| (opcode.name.to_string(), opcode.value.to_string()))
                .collect(),
            choke_group,
            polyphony: region.polyphony,
        }
    }
}

/// The region of `sample` on `key` of a Pad with default Pad Settings.
fn default_region(sample: &'static str, key: i8) -> ExpectedRegion {
    ExpectedRegion {
        sample,
        key,
        volume: 0.0,
        pan: 0.0,
        transpose: 0,
        tune: 0.0,
        attack: 0.0,
        release: 0.0,
        filter: None,
        loop_mode: sfz::LoopMode::OneShot,
        unknown: Vec::new(),
        choke_group: None,
        polyphony: Some(1),
    }
}

/// `direction=reverse`, which the parser keeps as an opcode it does not play.
fn reverse() -> Vec<(String, String)> {
    vec![("direction".to_owned(), "reverse".to_owned())]
}

#[test]
fn m3_ac_07_the_sfz_maps_each_chop_file_with_its_pad_settings() {
    let source = TestSource {
        rate: 48_000,
        channels: Channels::Stereo,
        frames: stereo_tones(10_000),
    };
    let filter = |filter_type, cutoff, resonance| Filter {
        filter_type,
        cutoff: Cutoff::new(cutoff).expect("in range"),
        resonance: Resonance::new(resonance).expect("in range"),
    };
    let chop = |pad, settings| TestChop {
        pad,
        source: 0,
        frames: 1_000..2_000,
        settings,
    };
    let chops = [
        chop(pad(Bank::A, 1), PadSettings::default()),
        chop(
            pad(Bank::A, 7),
            PadSettings {
                volume: Volume::new(-6.5).expect("in range"),
                pan: Pan::new(-40).expect("in range"),
                semitones: Semitones::new(3).expect("in range"),
                cents: Cents::new(-30).expect("in range"),
                attack: Attack::new(0.05).expect("in range"),
                release: Release::new(0.25).expect("in range"),
                filter: filter(FilterType::LowPass, 2_000.0, 30.0),
                reverse: true,
                trigger_mode: TriggerMode::Gate,
                voice_mode: VoiceMode::Poly,
                choke_group: ChokeGroup::new(3).expect("in range"),
                ..PadSettings::default()
            },
        ),
        chop(
            pad(Bank::B, 2),
            PadSettings {
                volume: Volume::SILENT,
                pan: Pan::new(100).expect("in range"),
                semitones: Semitones::new(-24).expect("in range"),
                cents: Cents::new(100).expect("in range"),
                attack: Attack::new(2.0).expect("in range"),
                release: Release::new(5.0).expect("in range"),
                filter: filter(FilterType::HighPass, 500.0, 100.0),
                looping: true,
                choke_group: ChokeGroup::new(8).expect("in range"),
                ..PadSettings::default()
            },
        ),
        chop(
            pad(Bank::C, 16),
            PadSettings {
                volume: Volume::new(6.0).expect("in range"),
                pan: Pan::new(-100).expect("in range"),
                semitones: Semitones::new(24).expect("in range"),
                cents: Cents::new(-100).expect("in range"),
                attack: Attack::new(0.001).expect("in range"),
                release: Release::new(0.01).expect("in range"),
                filter: filter(FilterType::HighPass, 20_000.0, 0.0),
                reverse: true,
                looping: true,
                trigger_mode: TriggerMode::Gate,
                voice_mode: VoiceMode::Poly,
                choke_group: ChokeGroup::new(1).expect("in range"),
            },
        ),
        chop(
            pad(Bank::D, 16),
            PadSettings {
                volume: Volume::new(-60.0).expect("in range"),
                filter: filter(FilterType::LowPass, 20.0, 2.0),
                trigger_mode: TriggerMode::Gate,
                ..PadSettings::default()
            },
        ),
    ];
    let (open, audio) = project(&[source], &chops);
    let folder = tempfile::tempdir().expect("a temporary folder");

    export_chop_files(
        open.project(),
        &audio,
        NAME,
        WavFormat::Int24,
        folder.path(),
    )
    .expect("export the Chop Files");

    let text = std::fs::read_to_string(folder.path().join("Night Drive.sfz")).expect("the SFZ");
    let parsed = sfz::Sfz::parse(&text).expect("the SFZ parses");
    // The parser warns about every opcode it does not play or reads out of range: here only
    // about `direction`, an SFZ v2 opcode it does not play, once for each reversed Pad.
    let direction = sfz::WarningKind::UnknownOpcode {
        name: "direction".into(),
        value: "reverse".into(),
    };
    let warnings: Vec<_> = parsed
        .warnings
        .iter()
        .map(|warning| &warning.kind)
        .collect();
    assert_eq!(warnings, [&direction, &direction]);
    let regions: Vec<_> = parsed.regions.iter().map(ExpectedRegion::of).collect();
    // Keys: 36 + Bank index × 16 + Pad index. Resonance: 20·log10(Q) dB with Q from 1/√2 at 0 %
    // to 10 at 100 %, worked out by hand: 30 % is Q 3.4950, 10.869 dB; 2 % is Q 0.8930, below
    // 0 dB.
    assert_eq!(
        regions,
        [
            default_region("A01-chop-01.wav", 36),
            ExpectedRegion {
                volume: -6.5,
                pan: -40.0,
                transpose: 3,
                tune: -30.0,
                attack: 0.05,
                release: 0.25,
                filter: Some((sfz::FilterType::Lowpass2, 2_000.0, 10.869)),
                loop_mode: sfz::LoopMode::NoLoop,
                unknown: reverse(),
                choke_group: Some(3),
                polyphony: None,
                ..default_region("A07-chop-07.wav", 42)
            },
            ExpectedRegion {
                volume: -144.0,
                pan: 100.0,
                transpose: -24,
                tune: 100.0,
                attack: 2.0,
                release: 5.0,
                filter: Some((sfz::FilterType::Highpass2, 500.0, 20.0)),
                loop_mode: sfz::LoopMode::Continuous,
                choke_group: Some(8),
                ..default_region("B02-chop-02.wav", 53)
            },
            ExpectedRegion {
                volume: 6.0,
                pan: -100.0,
                transpose: 24,
                tune: -100.0,
                attack: 0.001,
                release: 0.01,
                filter: Some((sfz::FilterType::Highpass2, 20_000.0, 0.0)),
                loop_mode: sfz::LoopMode::Continuous,
                unknown: reverse(),
                choke_group: Some(1),
                polyphony: None,
                ..default_region("C16-chop-16.wav", 83)
            },
            ExpectedRegion {
                volume: -60.0,
                filter: Some((sfz::FilterType::Lowpass2, 20.0, 0.0)),
                loop_mode: sfz::LoopMode::NoLoop,
                ..default_region("D16-chop-16.wav", 99)
            },
        ]
    );
    // A Pad whose filter is off gets none of the filter's opcodes: the parser would take a
    // `fil_type` or a `resonance` of its default for one not written.
    for opcode in ["fil_type=", "cutoff=", "resonance="] {
        assert_eq!(text.matches(opcode).count(), 4, "{opcode} for each filter");
    }
}

#[test]
fn issue_176_a_chop_without_audio_gets_no_chop_file_and_no_region() {
    let source = || TestSource {
        rate: 48_000,
        channels: Channels::Stereo,
        frames: stereo_tones(4_800),
    };
    let chop = |pad, source, frames| TestChop {
        pad,
        source,
        frames,
        settings: PadSettings::default(),
    };
    let (open, mut audio) = project(
        &[source(), source(), source()],
        &[
            chop(pad(Bank::A, 1), 0, 0..4_800),
            chop(pad(Bank::A, 2), 1, 0..4_800),
            chop(pad(Bank::A, 3), 2, 2_000..4_800),
        ],
    );
    // The second Source's file is missing from the Project, so the app has no audio of it. The
    // third one decodes shorter than the Project records it, as a new decoder might, and ends
    // before A3's Chop starts.
    audio.remove(&SourceId(1));
    let short = StereoBuffer::new(SampleRate::from_hz(48_000), stereo_tones(1_000));
    audio.insert(SourceId(2), short);
    let folder = tempfile::tempdir().expect("a temporary folder");

    let files = export_chop_files(
        open.project(),
        &audio,
        NAME,
        WavFormat::Float32,
        folder.path(),
    )
    .expect("export the Chop Files");

    let names = ["A01-chop-01.wav", "Night Drive.sfz"];
    assert_eq!(files, paths(folder.path(), &names));
    assert_eq!(file_names(folder.path()), names);
    let text = std::fs::read_to_string(&files[1]).expect("the SFZ");
    let parsed = sfz::Sfz::parse(&text).expect("the SFZ parses");
    let samples: Vec<_> = parsed.regions.iter().map(|r| &*r.sample).collect();
    assert_eq!(samples, ["A01-chop-01.wav"]);
}
