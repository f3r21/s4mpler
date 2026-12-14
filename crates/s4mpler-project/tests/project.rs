//! Project seam (ADR-0010 seam 3): saving and loading returns an equal Project, and
//! every edit undoes and redoes exactly; and the folders of untitled Projects.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use s4mpler_project::{
    Attack, Bank, Bars, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, EditError,
    Filter, FilterType, Hit, OpenProject, Pad, PadId, PadSettings, Pan, PatternId, Project,
    ProjectFileError, ProjectTempo, Release, Repeats, Resonance, Semitones, SongEntry, Source,
    SourceFrames, SourceId, Swing, SwingAmount, SwingResolution, Ticks, TimeSignature, TriggerMode,
    UntitledProjects, Velocity, VoiceMode, Volume,
};
use serde_json::json;

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("a Pad number from 1 to 16")
}

fn chop(source: u32, start: u64, end: u64) -> Chop {
    Chop {
        source: SourceId(source),
        start: SourceFrames(start),
        end: SourceFrames(end),
    }
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn project_folder(temp: &tempfile::TempDir) -> PathBuf {
    temp.path().join("Test.s4mpler")
}

/// The Project described by `tests/golden/project_v1.json`, built through edits.
fn golden_project() -> OpenProject {
    let mut open = OpenProject::new(Project::new());
    let sources = [
        Source {
            id: SourceId(0),
            file_name: "break.wav".into(),
            content_hash: ContentHash(
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".into(),
            ),
            sample_rate: 44_100,
            channels: Channels::Stereo,
            length: SourceFrames(441_000),
        },
        Source {
            id: SourceId(1),
            file_name: "vox.aiff".into(),
            content_hash: ContentHash(
                "sha256:60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752".into(),
            ),
            sample_rate: 48_000,
            channels: Channels::Mono,
            length: SourceFrames(96_000),
        },
    ];
    for source in sources {
        open.apply(Edit::AddSource(source)).expect("add Source");
    }
    let a1 = pad(Bank::A, 1);
    let edits = [
        Edit::CreateChop {
            chop: chop(0, 0, 22_050),
            selected: a1,
            bank: Bank::A,
        },
        Edit::CreateChop {
            chop: chop(1, 1_000, 48_000),
            selected: a1,
            bank: Bank::A,
        },
        Edit::SetPadSettings {
            pad: pad(Bank::A, 2),
            settings: PadSettings {
                volume: Volume::SILENT,
                pan: Pan::new(-100).unwrap(),
                semitones: Semitones::new(12).unwrap(),
                cents: Cents::new(-7).unwrap(),
                attack: Attack::new(0.25).unwrap(),
                release: Release::new(1.5).unwrap(),
                filter: Filter {
                    filter_type: FilterType::LowPass,
                    cutoff: Cutoff::new(440.0).unwrap(),
                    resonance: Resonance::new(25.0).unwrap(),
                },
                reverse: true,
                looping: true,
                trigger_mode: TriggerMode::Gate,
                voice_mode: VoiceMode::Poly,
                choke_group: ChokeGroup::new(3).unwrap(),
            },
        },
        Edit::SetPadSettings {
            pad: pad(Bank::B, 5),
            settings: PadSettings {
                volume: Volume::new(-6.5).unwrap(),
                filter: Filter {
                    filter_type: FilterType::HighPass,
                    cutoff: Cutoff::MIN,
                    resonance: Resonance::MAX,
                },
                ..PadSettings::default()
            },
        },
        Edit::CreateChop {
            chop: chop(0, 400_000, 441_000),
            selected: pad(Bank::D, 16),
            bank: Bank::D,
        },
        Edit::SetPadSettings {
            pad: pad(Bank::D, 16),
            settings: PadSettings {
                volume: Volume::MAX,
                pan: Pan::MAX,
                ..PadSettings::default()
            },
        },
    ];
    for edit in edits {
        open.apply(edit).expect("golden edit");
    }
    open
}

/// The Project described by `tests/golden/project_v2.json`: the one of version 1 with
/// three Patterns and a Song.
fn golden_sequencer_project() -> OpenProject {
    let mut open = golden_project();
    let [first, second] = [0, 1].map(PatternId);
    let hit = |tick, pad, velocity, length| Hit {
        tick: Ticks(tick),
        pad,
        velocity: Velocity::new(velocity).unwrap(),
        length: Ticks(length),
    };
    let entry = |pattern, repeats| {
        Edit::AddSongEntry(SongEntry {
            pattern,
            repeats: Repeats::new(repeats).unwrap(),
        })
    };
    let edits = [
        Edit::AddHit {
            pattern: first,
            hit: hit(0, pad(Bank::A, 1), 100, 240),
        },
        Edit::AddHit {
            pattern: first,
            hit: hit(960, pad(Bank::A, 2), 127, 19_200),
        },
        Edit::AddHit {
            pattern: first,
            hit: hit(960, pad(Bank::D, 16), 1, 1),
        },
        Edit::CreatePattern,
        Edit::RenamePattern {
            pattern: second,
            name: "Verse “6/8”".into(),
        },
        Edit::SetPatternBars {
            pattern: second,
            bars: Bars::new(4).unwrap(),
        },
        Edit::SetTimeSignature {
            pattern: second,
            time_signature: TimeSignature::SixEight,
        },
        Edit::SetSwing {
            pattern: second,
            swing: Swing {
                amount: SwingAmount::new(62).unwrap(),
                resolution: SwingResolution::Eighth,
            },
        },
        // Four bars of 6/8 end at tick 11520.
        Edit::AddHit {
            pattern: second,
            hit: hit(11_519, pad(Bank::B, 5), 64, 480),
        },
        Edit::CreatePattern,
        entry(second, 99),
        entry(first, 1),
        entry(second, 2),
        Edit::SetProjectTempo(ProjectTempo::from_tenths(937).unwrap()),
        Edit::SetMetronomeVolume(Volume::new(-4.5).unwrap()),
    ];
    for edit in edits {
        open.apply(edit).expect("golden edit");
    }
    open
}

#[test]
fn m1_ac_23_empty_project_survives_save_and_load() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    let project = Project::new();

    project.save(&folder).expect("save");
    let loaded = OpenProject::load(&folder).expect("load");

    assert_eq!(loaded.project(), &project);
}

#[test]
fn m1_ac_23_golden_project_json_schema_version_1() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    std::fs::create_dir_all(&folder).expect("create folder");
    std::fs::copy(golden_path("project_v1.json"), folder.join("project.json"))
        .expect("copy golden into the folder");

    let loaded = OpenProject::load(&folder).expect("load golden project.json");

    let project = loaded.project();
    assert_eq!(project, golden_project().project());
    assert_eq!(project.tempo().tenths(), 1200, "120.0 BPM");
    assert_eq!(project.metronome_volume().decibels(), 0.0);
    let [pattern] = project.patterns() else {
        panic!("one Pattern, not {}", project.patterns().len());
    };
    assert_eq!(pattern.hits, []);
    assert_eq!(project.song(), []);
}

#[test]
fn m2_ac_21_golden_project_json_schema_version_2() {
    let golden = golden_path("project_v2.json");
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    let expected = golden_sequencer_project();

    expected.save(&folder).expect("save");
    let written = std::fs::read_to_string(folder.join("project.json")).expect("read project.json");
    if std::env::var_os("S4MPLER_BLESS").is_some() {
        std::fs::write(&golden, &written).expect("write golden project.json");
        return;
    }

    let golden_text = std::fs::read_to_string(&golden).expect("read golden project.json");
    assert_eq!(
        written, golden_text,
        "saved project.json differs from the golden file"
    );
    let loaded = OpenProject::load(&folder).expect("load the same text as the golden file");
    assert_eq!(loaded.project(), expected.project());
}

#[test]
fn a_version_1_project_json_is_saved_as_version_2() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    let recovery = folder.join(".recovery");
    std::fs::create_dir_all(&recovery).expect("create folders");
    for place in [&folder, &recovery] {
        std::fs::copy(golden_path("project_v1.json"), place.join("project.json"))
            .expect("copy golden into the folder");
    }
    let schema_version = |place: &Path| {
        let json = std::fs::read_to_string(place.join("project.json")).expect("read project.json");
        let json: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        json["schema_version"].clone()
    };

    let recovered = Project::load_recovery(&folder).expect("load the recovery copy");
    assert_eq!(&recovered, golden_project().project());
    recovered.save_recovery(&folder).expect("save the copy");
    assert_eq!(schema_version(&recovery), 2);
    assert_eq!(schema_version(&folder), 1, "the saved file stays");

    let loaded = OpenProject::load(&folder).expect("load");
    loaded.save(&folder).expect("save");
    assert_eq!(schema_version(&folder), 2);
}

#[test]
fn m1_ac_23_save_creates_the_project_folder_layout() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);

    Project::new().save(&folder).expect("save");

    for entry in ["project.json", "sources", "recordings"] {
        assert!(Path::exists(&folder.join(entry)), "{entry} missing");
    }
}

mod strategies {
    use proptest::prelude::*;
    use s4mpler_project::{
        Attack, Bank, Bars, Cents, Channels, ChokeGroup, Chop, ContentHash, Cutoff, Edit, Filter,
        FilterType, Hit, PadId, PadSettings, Pan, PatternId, ProjectTempo, Release, Repeats,
        Resonance, Semitones, SongEntry, Source, SourceFrames, SourceId, Swing, SwingAmount,
        SwingResolution, Ticks, TimeSignature, TriggerMode, Velocity, VoiceMode, Volume,
    };

    pub fn pad_id() -> impl Strategy<Value = PadId> {
        (0..4_usize, 1..=16_u8)
            .prop_map(|(bank, number)| PadId::new(Bank::ALL[bank], number).unwrap())
    }

    fn volume() -> impl Strategy<Value = Volume> {
        prop_oneof![
            Just(Volume::SILENT),
            (-120.0_f32..=6.0).prop_map(|db| Volume::new(db).unwrap()),
        ]
    }

    prop_compose! {
        pub fn pad_settings()(
            volume in volume(),
            pan in -100_i8..=100,
            semitones in -24_i8..=24,
            cents in -100_i8..=100,
            attack in 0.0_f32..=2.0,
            release in 0.0_f32..=5.0,
            filter_type in prop_oneof![
                Just(FilterType::Off), Just(FilterType::LowPass), Just(FilterType::HighPass)
            ],
            cutoff in 20.0_f32..=20_000.0,
            resonance in 0.0_f32..=100.0,
            reverse in any::<bool>(),
            looping in any::<bool>(),
            gate in any::<bool>(),
            poly in any::<bool>(),
            choke_group in 0_u8..=8,
        ) -> PadSettings {
            PadSettings {
                volume,
                pan: Pan::new(pan).unwrap(),
                semitones: Semitones::new(semitones).unwrap(),
                cents: Cents::new(cents).unwrap(),
                attack: Attack::new(attack).unwrap(),
                release: Release::new(release).unwrap(),
                filter: Filter {
                    filter_type,
                    cutoff: Cutoff::new(cutoff).unwrap(),
                    resonance: Resonance::new(resonance).unwrap(),
                },
                reverse,
                looping,
                trigger_mode: if gate { TriggerMode::Gate } else { TriggerMode::OneShot },
                voice_mode: if poly { VoiceMode::Poly } else { VoiceMode::Mono },
                choke_group: ChokeGroup::new(choke_group).unwrap(),
            }
        }
    }

    prop_compose! {
        fn source(id: u32)(
            file_name in "[A-Za-z0-9 _.()é-]{1,40}",
            hash in "[0-9a-f]{64}",
            sample_rate in prop_oneof![Just(44_100_u32), Just(48_000), 8_000_u32..=192_000],
            stereo in any::<bool>(),
            length in 1_u64..=(15 * 60 * 192_000),
        ) -> Source {
            Source {
                id: SourceId(id),
                file_name,
                content_hash: ContentHash(format!("sha256:{hash}")),
                sample_rate,
                channels: if stereo { Channels::Stereo } else { Channels::Mono },
                length: SourceFrames(length),
            }
        }
    }

    /// A Source index and Chop boundaries as fractions of its length.
    type RawChop = (u32, f64, f64);

    /// An edit whose Chop boundaries are still fractions of the Source length.
    #[derive(Clone, Debug)]
    pub enum RawEdit {
        CreateChop(RawChop, PadId),
        SetChopBoundaries(RawChop, PadId),
        DeleteChop(PadId),
        MovePad(PadId, PadId),
        SetPadSettings(PadId, PadSettings),
    }

    fn raw_edit(source_count: u32) -> impl Strategy<Value = RawEdit> {
        let chop = move || (0..source_count, 0.0_f64..1.0, 0.0_f64..1.0);
        prop_oneof![
            3 => (chop(), pad_id()).prop_map(|(c, p)| RawEdit::CreateChop(c, p)),
            1 => (chop(), pad_id()).prop_map(|(c, p)| RawEdit::SetChopBoundaries(c, p)),
            1 => pad_id().prop_map(RawEdit::DeleteChop),
            1 => (pad_id(), pad_id()).prop_map(|(a, b)| RawEdit::MovePad(a, b)),
            2 => (pad_id(), pad_settings()).prop_map(|(p, s)| RawEdit::SetPadSettings(p, s)),
        ]
    }

    impl RawEdit {
        fn resolve(self, lengths: &[u64]) -> Edit {
            let frames = |(source, a, b): RawChop| {
                let length = lengths[source as usize] as f64;
                let (start, end) = if a <= b { (a, b) } else { (b, a) };
                Chop {
                    source: SourceId(source),
                    start: SourceFrames((start * length) as u64),
                    end: SourceFrames((end * length).ceil() as u64),
                }
            };
            match self {
                Self::CreateChop(c, selected) => Edit::CreateChop {
                    chop: frames(c),
                    selected,
                    bank: selected.bank(),
                },
                Self::SetChopBoundaries(c, pad) => {
                    let chop = frames(c);
                    Edit::SetChopBoundaries {
                        pad,
                        start: chop.start,
                        end: chop.end,
                    }
                }
                Self::DeleteChop(pad) => Edit::DeleteChop { pad },
                Self::MovePad(from, to) => Edit::MovePad { from, to },
                Self::SetPadSettings(pad, settings) => Edit::SetPadSettings { pad, settings },
            }
        }
    }

    /// The Sources of a random Project, then random edits on them. Some edits are
    /// refused (an empty Pad, an empty Chop); applying them changes nothing.
    pub fn edits() -> impl Strategy<Value = Vec<Edit>> {
        (1..4_u32)
            .prop_flat_map(|count| {
                let sources: Vec<_> = (0..count).map(source).collect();
                (sources, proptest::collection::vec(raw_edit(count), 0..80))
            })
            .prop_map(|(sources, raw)| {
                let lengths: Vec<u64> = sources.iter().map(|s| s.length.0).collect();
                let mut edits: Vec<Edit> = sources.into_iter().map(Edit::AddSource).collect();
                edits.extend(raw.into_iter().map(|edit| edit.resolve(&lengths)));
                edits
            })
    }

    /// One of the first Patterns of a Project.
    fn pattern_id() -> impl Strategy<Value = PatternId> {
        (0..5_u32).prop_map(PatternId)
    }

    prop_compose! {
        /// A Hit anywhere in the longest Pattern.
        fn hit()(
            tick in 0..19_200_u32,
            pad in pad_id(),
            velocity in 1..=127_u8,
            length in 1..=19_200_u32,
        ) -> Hit {
            Hit {
                tick: Ticks(tick),
                pad,
                velocity: Velocity::new(velocity).unwrap(),
                length: Ticks(length),
            }
        }
    }

    fn swing() -> impl Strategy<Value = Swing> {
        (50..=75_u8, any::<bool>()).prop_map(|(amount, eighth)| Swing {
            amount: SwingAmount::new(amount).unwrap(),
            resolution: if eighth {
                SwingResolution::Eighth
            } else {
                SwingResolution::Sixteenth
            },
        })
    }

    fn sequencer_edit() -> impl Strategy<Value = Edit> {
        let time_signature = proptest::sample::select(vec![
            TimeSignature::ThreeFour,
            TimeSignature::FourFour,
            TimeSignature::FiveFour,
            TimeSignature::SixEight,
            TimeSignature::SevenEight,
        ]);
        prop_oneof![
            2 => Just(Edit::CreatePattern),
            1 => pattern_id().prop_map(Edit::DuplicatePattern),
            1 => pattern_id().prop_map(Edit::DeletePattern),
            1 => (pattern_id(), any::<String>())
                .prop_map(|(pattern, name)| Edit::RenamePattern { pattern, name }),
            2 => (pattern_id(), 1..=4_u8).prop_map(|(pattern, bars)| Edit::SetPatternBars {
                pattern,
                bars: Bars::new(bars).unwrap(),
            }),
            2 => (pattern_id(), time_signature).prop_map(|(pattern, time_signature)| {
                Edit::SetTimeSignature { pattern, time_signature }
            }),
            1 => (pattern_id(), swing())
                .prop_map(|(pattern, swing)| Edit::SetSwing { pattern, swing }),
            20 => (pattern_id(), hit()).prop_map(|(pattern, hit)| Edit::AddHit { pattern, hit }),
            5 => (pattern_id(), 1..=99_u8).prop_map(|(pattern, repeats)| {
                Edit::AddSongEntry(SongEntry {
                    pattern,
                    repeats: Repeats::new(repeats).unwrap(),
                })
            }),
            1 => (400..=2_500_u16).prop_map(|tenths| {
                Edit::SetProjectTempo(ProjectTempo::from_tenths(tenths).unwrap())
            }),
            1 => volume().prop_map(Edit::SetMetronomeVolume),
        ]
    }

    /// Random edits of the Patterns, the Song, the Project Tempo and the Metronome
    /// volume. Some are refused (a Pattern that doesn't exist, a Hit past its end).
    pub fn sequencer_edits() -> impl Strategy<Value = Vec<Edit>> {
        proptest::collection::vec(sequencer_edit(), 0..200)
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    #[test]
    fn m1_ac_23_random_project_survives_save_and_load(edits in strategies::edits()) {
        let mut open = OpenProject::new(Project::new());
        for edit in edits {
            // A refused edit leaves the Project unchanged; the rest build it up.
            let _ = open.apply(edit);
        }
        let temp = tempfile::tempdir().expect("temporary folder");
        let folder = project_folder(&temp);

        open.save(&folder).expect("save");
        let loaded = OpenProject::load(&folder).expect("load");

        proptest::prop_assert_eq!(loaded.project(), open.project());
    }

    #[test]
    fn m2_ac_21_random_patterns_and_song_survive_save_and_load(
        edits in strategies::sequencer_edits(),
    ) {
        let mut open = OpenProject::new(Project::new());
        for edit in edits {
            // A refused edit leaves the Project unchanged; the rest build it up.
            let _ = open.apply(edit);
        }
        let temp = tempfile::tempdir().expect("temporary folder");
        let folder = project_folder(&temp);

        open.save(&folder).expect("save");
        let loaded = OpenProject::load(&folder).expect("load");
        proptest::prop_assert_eq!(loaded.project(), open.project());

        open.project().save_recovery(&folder).expect("save the recovery copy");
        let recovered = Project::load_recovery(&folder).expect("load the recovery copy");
        proptest::prop_assert_eq!(&recovered, open.project());
    }
}

/// Applies `edit` to the golden Project, then checks that undo returns the state before
/// it and redo the state after it (M1-AC-21). Returns the state after the edit.
fn assert_undo_and_redo_restore(edit: Edit) -> Project {
    let mut open = golden_project();
    let before = open.project().clone();
    open.apply(edit).expect("edit applies");
    let after = open.project().clone();
    assert_ne!(after, before, "the edit changes the Project");

    assert!(open.undo(), "undo");
    assert_eq!(open.project(), &before, "state after undo");
    assert!(open.redo(), "redo");
    assert_eq!(open.project(), &after, "state after redo");
    after
}

#[test]
fn m1_ac_21_add_source_undoes_and_redoes() {
    let after = assert_undo_and_redo_restore(Edit::AddSource(Source {
        id: SourceId(2),
        file_name: "keys.flac".into(),
        content_hash: ContentHash("sha256:00".into()),
        sample_rate: 96_000,
        channels: Channels::Stereo,
        length: SourceFrames(10),
    }));
    assert_eq!(after.sources().len(), 3);
}

#[test]
fn m1_ac_21_create_chop_undoes_and_redoes() {
    let after = assert_undo_and_redo_restore(Edit::CreateChop {
        chop: chop(1, 0, 10),
        selected: pad(Bank::A, 1),
        bank: Bank::A,
    });
    assert_eq!(after.pad(pad(Bank::A, 3)).chop, Some(chop(1, 0, 10)));
}

#[test]
fn m1_ac_21_set_chop_boundaries_undoes_and_redoes() {
    let after = assert_undo_and_redo_restore(Edit::SetChopBoundaries {
        pad: pad(Bank::A, 1),
        start: SourceFrames(100),
        end: SourceFrames(200),
    });
    assert_eq!(after.pad(pad(Bank::A, 1)).chop, Some(chop(0, 100, 200)));
}

#[test]
fn m1_ac_21_delete_chop_undoes_and_redoes() {
    let after = assert_undo_and_redo_restore(Edit::DeleteChop {
        pad: pad(Bank::A, 2),
    });
    assert_eq!(after.pad(pad(Bank::A, 2)).chop, None);
}

#[test]
fn m1_ac_21_set_pad_settings_undoes_and_redoes() {
    let settings = PadSettings {
        reverse: true,
        ..PadSettings::default()
    };
    let after = assert_undo_and_redo_restore(Edit::SetPadSettings {
        pad: pad(Bank::C, 9),
        settings,
    });
    assert_eq!(after.pad(pad(Bank::C, 9)).settings, settings);
}

#[test]
fn m1_ac_21_m1_ac_31_move_pad_onto_empty_pad_undoes_and_redoes() {
    let golden = golden_project();
    let moved = golden.project().pad(pad(Bank::A, 2)).clone();

    let after = assert_undo_and_redo_restore(Edit::MovePad {
        from: pad(Bank::A, 2),
        to: pad(Bank::C, 3),
    });

    assert_eq!(after.pad(pad(Bank::C, 3)), &moved);
    assert_eq!(after.pad(pad(Bank::A, 2)).chop, None);
}

#[test]
fn m1_ac_31_move_pad_onto_empty_pad_leaves_the_source_pad_empty_with_default_settings() {
    let golden = golden_project();
    let moved = golden.project().pad(pad(Bank::A, 2)).clone();

    // B5 holds no Chop but has Pad Settings of its own.
    let after = assert_undo_and_redo_restore(Edit::MovePad {
        from: pad(Bank::A, 2),
        to: pad(Bank::B, 5),
    });

    assert_eq!(after.pad(pad(Bank::B, 5)), &moved);
    assert_eq!(after.pad(pad(Bank::A, 2)), &Pad::default());
}

#[test]
fn m1_ac_21_m1_ac_31_move_pad_onto_pad_with_chop_swaps_and_undoes() {
    let golden = golden_project();
    let a1 = golden.project().pad(pad(Bank::A, 1)).clone();
    let d16 = golden.project().pad(pad(Bank::D, 16)).clone();

    let after = assert_undo_and_redo_restore(Edit::MovePad {
        from: pad(Bank::A, 1),
        to: pad(Bank::D, 16),
    });

    assert_eq!(after.pad(pad(Bank::A, 1)), &d16);
    assert_eq!(after.pad(pad(Bank::D, 16)), &a1);
}

#[test]
fn m1_ac_22_history_undoes_the_most_recent_200_of_201_edits() {
    let mut open = OpenProject::new(Project::new());
    let a1 = pad(Bank::A, 1);
    let set_volume = |decibels: f32| Edit::SetPadSettings {
        pad: a1,
        settings: PadSettings {
            volume: Volume::new(decibels).unwrap(),
            ..PadSettings::default()
        },
    };
    for edit in 1..=201_u8 {
        open.apply(set_volume(-f32::from(edit))).expect("edit");
    }

    for undone in 1..=200 {
        assert!(open.undo(), "undo {undone}");
    }
    assert!(!open.undo(), "the first edit is no longer in the history");
    assert_eq!(
        open.project().pad(a1).settings.volume,
        Volume::new(-1.0).unwrap()
    );
}

#[test]
fn loading_a_project_clears_the_history() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    golden_project().save(&folder).expect("save");

    let mut loaded = OpenProject::load(&folder).expect("load");

    assert!(!loaded.undo(), "nothing to undo after loading");
    assert!(!loaded.redo(), "nothing to redo after loading");
}

#[test]
fn m1_ac_10_creating_a_chop_with_all_64_pads_full_leaves_the_project_unchanged() {
    let mut open = golden_project();
    let a1 = pad(Bank::A, 1);
    let new_chop = |bank| Edit::CreateChop {
        chop: chop(0, 0, 1),
        selected: a1,
        bank,
    };
    while open.project().pad_for_new_chop(a1, Bank::A).is_some() {
        open.apply(new_chop(Bank::A)).expect("an empty Pad remains");
    }
    let full = open.project().clone();

    assert_eq!(
        open.apply(new_chop(Bank::B)),
        Err(EditError::AllPadsHoldChops)
    );
    assert_eq!(open.project(), &full);
    assert!(open.undo());
    assert_ne!(
        open.project(),
        &full,
        "the refused edit is not in the history"
    );
}

#[test]
fn m1_ac_07_new_chop_goes_to_the_next_empty_pad_then_the_following_banks() {
    let mut open = OpenProject::new(Project::new());
    open.apply(Edit::AddSource(Source {
        id: SourceId(0),
        file_name: "a.wav".into(),
        content_hash: ContentHash("sha256:00".into()),
        sample_rate: 48_000,
        channels: Channels::Mono,
        length: SourceFrames(100),
    }))
    .expect("add Source");
    let selected = pad(Bank::D, 15);
    let mut landed = Vec::new();
    for _ in 0..3 {
        landed.push(open.project().pad_for_new_chop(selected, Bank::D));
        open.apply(Edit::CreateChop {
            chop: chop(0, 0, 100),
            selected,
            bank: Bank::D,
        })
        .expect("create Chop");
    }

    assert_eq!(
        landed,
        [
            Some(pad(Bank::D, 15)),
            Some(pad(Bank::D, 16)),
            Some(pad(Bank::A, 1))
        ]
    );
}

#[test]
fn out_of_range_pad_setting_in_project_json_is_refused() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    std::fs::create_dir_all(&folder).expect("create folder");
    let golden = std::fs::read_to_string(golden_path("project_v1.json")).expect("read golden");
    let broken = golden.replacen("\"choke_group\": 3", "\"choke_group\": 9", 1);
    assert_ne!(broken, golden);
    std::fs::write(folder.join("project.json"), broken).expect("write project.json");

    let error = OpenProject::load(&folder).expect_err("choke group 9 is out of range");

    assert!(error.to_string().contains("choke group"), "{error}");
}

/// Loads the version 2 golden `project.json` once `change` has changed it.
fn load_golden_with(
    change: impl FnOnce(&mut serde_json::Value),
) -> Result<OpenProject, ProjectFileError> {
    let golden = std::fs::read_to_string(golden_path("project_v2.json")).expect("read golden");
    let mut json: serde_json::Value = serde_json::from_str(&golden).expect("JSON");
    change(&mut json);
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    std::fs::create_dir_all(&folder).expect("create folder");
    std::fs::write(folder.join("project.json"), json.to_string()).expect("write project.json");

    OpenProject::load(&folder)
}

/// Why the version 2 golden `project.json` can't be loaded once `change` has changed it.
fn refusal_of_golden_with(change: impl FnOnce(&mut serde_json::Value)) -> String {
    let error = load_golden_with(change).expect_err("the changed file is refused");
    error.to_string()
}

/// The version 2 golden Project with the id of its last Pattern, "Pattern 2", changed
/// to `id`.
fn golden_with_last_pattern_id(id: u32) -> OpenProject {
    load_golden_with(|json| json["patterns"][2]["id"] = json!(id)).expect("the id is valid")
}

/// Fails unless saving and loading `open` gives an equal Project.
fn assert_round_trips(open: &OpenProject) {
    let temp = tempfile::tempdir().expect("temporary folder");
    let folder = project_folder(&temp);
    open.save(&folder).expect("save");
    let loaded = OpenProject::load(&folder).expect("load");
    assert_eq!(loaded.project(), open.project());
}

#[test]
fn m2_ac_21_project_json_with_the_highest_pattern_or_source_id_loads_and_round_trips() {
    let highest_pattern = golden_with_last_pattern_id(4_294_967_295);
    assert_eq!(
        highest_pattern.project().patterns()[2].id,
        PatternId(4_294_967_295)
    );
    assert_round_trips(&highest_pattern);

    let highest_source = load_golden_with(|json| {
        json["sources"][1]["id"] = json!(4_294_967_295_u32);
        // Pad A2 plays the Source.
        json["banks"]["A"][1]["chop"]["source"] = json!(4_294_967_295_u32);
    })
    .expect("the id is valid");
    assert_eq!(
        highest_source.project().sources()[1].id,
        SourceId(4_294_967_295)
    );
    assert_round_trips(&highest_source);
}

#[test]
fn a_new_pattern_is_refused_when_no_id_is_left() {
    let mut open = golden_with_last_pattern_id(4_294_967_295);
    let before = open.project().clone();

    for edit in [
        Edit::CreatePattern,
        Edit::DuplicatePattern(PatternId(0)),
        Edit::DuplicatePattern(PatternId(4_294_967_295)),
    ] {
        let error = open.apply(edit.clone()).expect_err("no id is left");
        assert_eq!(
            error.to_string(),
            "no id is left for a new Pattern: a Pattern has the highest one, 4294967295",
            "{edit:?}"
        );
    }

    assert_eq!(open.project(), &before);
    assert!(!open.undo(), "the history stays empty");
}

#[test]
fn the_highest_id_goes_to_one_more_pattern() {
    for edit in [Edit::CreatePattern, Edit::DuplicatePattern(PatternId(0))] {
        let mut open = golden_with_last_pattern_id(4_294_967_294);

        open.apply(edit.clone()).expect("one id is left");

        assert!(open.project().pattern(PatternId(4_294_967_295)).is_some());
        assert_round_trips(&open);
        assert_eq!(open.apply(edit), Err(EditError::NoPatternIdLeft));
    }
}

#[test]
fn data_past_the_limits_in_project_json_is_refused() {
    for (place, value, reason) in [
        ("/patterns", json!([]), "holds no Pattern"),
        ("/patterns/1/id", json!(0), "two Patterns have the id 0"),
        ("/patterns/0/bars", json!(5), "bars 5 is outside"),
        ("/patterns/0/time_signature", json!("9/8"), "9/8"),
        ("/patterns/0/swing/amount", json!(76), "swing 76 is outside"),
        ("/patterns/0/swing/resolution", json!("1/4"), "1/4"),
        ("/patterns/0/hits/0/pad", json!("A17"), "\"A17\" is not"),
        ("/patterns/0/hits/0/pad", json!("A01"), "\"A01\" is not"),
        ("/patterns/0/hits/0/pad", json!("E1"), "\"E1\" is not"),
        ("/patterns/0/hits/0/pad", json!(""), "\"\" is not"),
        ("/patterns/0/hits/0/pad", json!("é1"), "\"é1\" is not"),
        ("/patterns/0/hits/0/velocity", json!(0), "velocity 0 is"),
        ("/patterns/0/hits/0/length", json!(0), "not 0"),
        ("/patterns/0/hits/0/length", json!(19_201), "not 19201"),
        // One bar of 4/4 ends at tick 3840, four bars of 6/8 at 11520.
        ("/patterns/0/hits/0/tick", json!(3_840), "tick 3840 is past"),
        ("/patterns/1/hits/0/tick", json!(11_520), "tick 11520 is"),
        ("/patterns/0/hits/2/pad", json!("A2"), "already has a Hit"),
        ("/song/0/pattern", json!(3), "no Pattern with id"),
        ("/song/0/repeats", json!(100), "repeats 100 is outside"),
        ("/tempo_tenths", json!(399), "Project Tempo 39.9 is"),
        ("/metronome_volume", json!(6.5), "volume 6.5 is outside"),
    ] {
        let error = refusal_of_golden_with(|json| {
            *json.pointer_mut(place).expect("in the golden file") = value.clone();
        });
        assert!(error.contains(reason), "{place} = {value}: {error}");
    }
}

#[test]
fn m2_ac_01_m2_ac_19_too_many_patterns_or_song_entries_in_project_json_are_refused() {
    let patterns = refusal_of_golden_with(|json| {
        let pattern = json["patterns"][2].clone();
        json["patterns"] = (0..100)
            .map(|id| {
                let mut pattern = pattern.clone();
                pattern["id"] = json!(id);
                pattern
            })
            .collect();
    });
    assert!(patterns.contains("at most 99 Patterns"), "{patterns}");

    let song = refusal_of_golden_with(|json| {
        json["song"] = vec![json["song"][0].clone(); 257].into();
    });
    assert!(song.contains("at most 256 Song Entries"), "{song}");
}

#[test]
fn version_2_project_json_without_a_part_of_the_sequencer_data_is_refused() {
    for part in ["patterns", "song", "tempo_tenths", "metronome_volume"] {
        let error = refusal_of_golden_with(|json| {
            let parts = json.as_object_mut().expect("an object");
            parts.remove(part).expect("in the golden file");
        });
        assert!(
            error.contains(&format!("missing field `{part}`")),
            "{part}: {error}"
        );
    }
}

#[test]
fn project_json_of_a_newer_version_is_refused_with_both_versions() {
    let error = refusal_of_golden_with(|json| json["schema_version"] = json!(3));

    assert_eq!(
        error,
        "project.json has schema version 3; this version of s4mpler reads up to version 2"
    );
}

/// Writes a recovery copy, dated `age` ago, and a Source file into `directory/name`.
fn write_untitled(directory: &Path, name: &str, age: Duration) -> PathBuf {
    let folder = directory.join(name);
    std::fs::create_dir_all(folder.join("sources")).expect("create sources/");
    std::fs::write(folder.join("sources/break.wav"), b"audio").expect("write the Source");
    Project::new()
        .save_recovery(&folder)
        .expect("write the recovery copy");
    std::fs::File::options()
        .write(true)
        .open(folder.join(".recovery/project.json"))
        .and_then(|copy| copy.set_modified(SystemTime::now() - age))
        .expect("date the recovery copy");
    folder
}

/// The folders of the untitled Projects that a clean-up of `untitled` finds, in order.
fn clean_up(mut untitled: UntitledProjects) -> Vec<PathBuf> {
    let found = untitled.clean_up().expect("the directory is readable");
    found.into_iter().map(|project| project.folder).collect()
}

#[test]
fn untitled_clean_up_lists_the_newest_recovery_copy_first_whatever_the_folder_names() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let minutes = |count: u64| Duration::from_secs(60 * count);
    let oldest = write_untitled(temp.path(), "Untitled 3.s4mpler", minutes(3));
    let newest = write_untitled(temp.path(), "Untitled 1.s4mpler", minutes(1));
    let middle = write_untitled(temp.path(), "Untitled 2.s4mpler", minutes(2));

    let found = clean_up(UntitledProjects::new(temp.path().to_owned()));

    assert_eq!(found, [newest, middle, oldest]);
}

#[test]
fn untitled_clean_up_deletes_only_untitled_projects_without_a_recovery_copy() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let directory = temp.path().join("Untitled");
    let recoverable = write_untitled(&directory, "Untitled 1.s4mpler", Duration::ZERO);
    let leftover = directory.join("Untitled 2.s4mpler");
    std::fs::create_dir_all(leftover.join("sources")).expect("create sources/");
    let saved = directory.join("Beat.s4mpler");
    Project::new().save(&saved).expect("save");
    let other = directory.join("Notes");
    std::fs::create_dir(&other).expect("create a folder");

    let found = clean_up(UntitledProjects::new(directory));

    assert_eq!(found, std::slice::from_ref(&recoverable));
    assert!(recoverable.join("sources/break.wav").exists());
    assert!(!leftover.exists(), "no recovery copy: deleted");
    assert!(saved.join("project.json").exists(), "a saved Project stays");
    assert!(other.exists(), "not a Project folder: left alone");
}

#[test]
fn untitled_clean_up_finds_nothing_before_the_first_untitled_project() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let mut untitled = UntitledProjects::new(temp.path().join("s4mpler/Untitled"));

    let found = untitled.clean_up().expect("the directory is created");
    assert!(found.is_empty());
}

#[test]
fn untitled_clean_up_leaves_the_projects_of_another_running_app_alone() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let mut running = UntitledProjects::new(temp.path().to_owned());
    running.clean_up().expect("the directory is readable");
    let recoverable = write_untitled(temp.path(), "Untitled 1.s4mpler", Duration::ZERO);
    let importing = running.new_folder();
    std::fs::create_dir_all(importing.join("sources")).expect("create sources/");

    let mut second = UntitledProjects::new(temp.path().to_owned());
    let found = second.clean_up().expect("the directory is readable");
    assert!(found.is_empty());
    assert!(importing.exists(), "open in the running app");

    drop((running, second));
    let found = clean_up(UntitledProjects::new(temp.path().to_owned()));
    assert_eq!(found, [recoverable]);
    assert!(!importing.exists(), "left by an app that no longer runs");
}

/// A process that is being started has copies of this one's open files for a moment. They
/// must not keep the Projects of an app that no longer runs from being found (#146).
#[test]
fn untitled_clean_up_finds_a_crashed_project_while_processes_are_started() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let left = write_untitled(temp.path(), "Untitled 1.s4mpler", Duration::ZERO);
    let start_processes = || {
        for _ in 0..200 {
            let status = std::process::Command::new("/usr/bin/true").status();
            assert!(status.expect("true runs").success());
        }
    };

    let (mut launches, mut missed) = (0, 0);
    std::thread::scope(|scope| {
        let starting = [(); 4].map(|()| scope.spawn(start_processes));
        while !starting.iter().all(|thread| thread.is_finished()) {
            // Each launch comes right after the app before it ended.
            let found = clean_up(UntitledProjects::new(temp.path().to_owned()));
            launches += 1;
            missed += usize::from(found != std::slice::from_ref(&left));
        }
    });

    assert_eq!(missed, 0, "of {launches} launches");
}

#[test]
fn untitled_delete_removes_the_whole_folder_but_never_a_saved_project() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let untitled = write_untitled(temp.path(), "Untitled 1.s4mpler", Duration::ZERO);
    let saved = temp.path().join("Untitled 2.s4mpler");
    Project::new().save(&saved).expect("save");

    UntitledProjects::delete(&untitled).expect("delete");
    UntitledProjects::delete(&untitled).expect("a folder that doesn't exist is fine");
    UntitledProjects::delete(&saved).expect("a saved Project is no error");

    assert!(!untitled.exists());
    assert!(saved.join("project.json").exists());
}

#[test]
fn untitled_delete_keeps_a_project_saved_inside_the_folder() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let untitled = write_untitled(temp.path(), "Untitled 1.s4mpler", Duration::ZERO);
    let inside = [
        untitled.join("Beat.s4mpler"),
        untitled.join("sources/Kicks.s4mpler"),
    ];
    for saved in &inside {
        Project::new().save(saved).expect("save");
    }

    UntitledProjects::delete(&untitled).expect("delete");

    for saved in &inside {
        assert!(saved.join("project.json").exists(), "{}", saved.display());
    }
    assert!(!untitled.join(".recovery").exists(), "nothing to restore");
    assert!(!untitled.join("sources/break.wav").exists());
}
