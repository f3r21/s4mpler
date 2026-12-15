//! Seam 3 of ADR-0010: the MIDI file Export of the current Pattern and of the Song, read
//! back with a Standard MIDI File reader of its own and compared event by event with
//! hand-checked values.

use std::path::Path;

use s4mpler_app::{Exported, export_midi};
use s4mpler_project::{
    Bank, Bars, Edit, Hit, OpenProject, PadId, PadSettings, PatternId, Project, ProjectTempo,
    Repeats, SongEntry, Swing, SwingAmount, SwingResolution, Ticks, TimeSignature, TriggerMode,
    Velocity,
};

/// A note of the MIDI file: when it starts and how long it lasts, in ticks, on which
/// channel (1 to 16), with which note number and velocity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Note {
    start: u64,
    length: u64,
    channel: u8,
    key: u8,
    velocity: u8,
}

/// A meta event of track 0 and its tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meta {
    /// Microseconds per quarter note.
    Tempo { tick: u64, micros: u32 },
    /// Numerator and the power of two of the denominator.
    TimeSignature { tick: u64, beats: u8, power: u8 },
}

/// A Standard MIDI File as read back.
#[derive(Debug)]
struct MidiFile {
    format: u16,
    division: u16,
    /// The meta events of each track, in file order, without End of Track.
    metas: Vec<Vec<Meta>>,
    /// The notes of each track, by start, then note number.
    notes: Vec<Vec<Note>>,
}

/// Reads a variable-length quantity at `at`.
fn read_vlq(bytes: &[u8], at: &mut usize) -> u64 {
    let mut value = 0;
    loop {
        let byte = bytes[*at];
        *at += 1;
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return value;
        }
    }
}

fn read_u16(bytes: &[u8]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Reads one track chunk's events. A note-off ends the oldest sounding note of its
/// channel and note number.
fn read_track(track: &[u8]) -> (Vec<Meta>, Vec<Note>) {
    let (mut metas, mut notes) = (Vec::new(), Vec::new());
    let mut sounding: Vec<Note> = Vec::new();
    let (mut at, mut tick, mut status) = (0, 0, 0);
    let mut ended = false;
    while at < track.len() {
        assert!(!ended, "events after End of Track");
        tick += read_vlq(track, &mut at);
        if track[at] & 0x80 != 0 {
            status = track[at];
            at += 1;
        }
        match status {
            0xff => {
                let kind = track[at];
                at += 1;
                let length = usize::try_from(read_vlq(track, &mut at)).expect("short");
                let data = &track[at..at + length];
                at += length;
                match kind {
                    0x51 => metas.push(Meta::Tempo {
                        tick,
                        micros: read_u32(&[0, data[0], data[1], data[2]]),
                    }),
                    0x58 => metas.push(Meta::TimeSignature {
                        tick,
                        beats: data[0],
                        power: data[1],
                    }),
                    0x2f => ended = true,
                    other => panic!("unexpected meta event {other:#x}"),
                }
            }
            0x80..=0x9f => {
                let (key, velocity) = (track[at], track[at + 1]);
                at += 2;
                let channel = (status & 0x0f) + 1;
                if status >= 0x90 && velocity > 0 {
                    sounding.push(Note {
                        start: tick,
                        length: 0,
                        channel,
                        key,
                        velocity,
                    });
                } else {
                    let index = sounding
                        .iter()
                        .position(|note| (note.channel, note.key) == (channel, key))
                        .expect("a note-off ends a sounding note");
                    let mut note = sounding.remove(index);
                    note.length = tick - note.start;
                    notes.push(note);
                }
            }
            other => panic!("unexpected status {other:#x}"),
        }
    }
    assert!(ended, "the track ends with End of Track");
    assert_eq!(sounding, [], "every note ends");
    notes.sort();
    (metas, notes)
}

/// Reads the Standard MIDI File at `path`.
fn read_midi(path: &Path) -> MidiFile {
    let bytes = std::fs::read(path).expect("read the MIDI file");
    assert_eq!(&bytes[0..4], b"MThd");
    assert_eq!(read_u32(&bytes[4..8]), 6, "header length");
    let tracks = read_u16(&bytes[10..12]);
    let mut file = MidiFile {
        format: read_u16(&bytes[8..10]),
        division: read_u16(&bytes[12..14]),
        metas: Vec::new(),
        notes: Vec::new(),
    };
    let mut at = 14;
    for _ in 0..tracks {
        assert_eq!(&bytes[at..at + 4], b"MTrk");
        let length = read_u32(&bytes[at + 4..at + 8]) as usize;
        let (metas, notes) = read_track(&bytes[at + 8..at + 8 + length]);
        file.metas.push(metas);
        file.notes.push(notes);
        at += 8 + length;
    }
    assert_eq!(at, bytes.len(), "nothing follows the last track");
    file
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pads 1 to 16")
}

fn hit(tick: u32, pad: PadId, velocity: u8, length: u32) -> Hit {
    Hit {
        tick: Ticks(tick),
        pad,
        velocity: Velocity::new(velocity).expect("1 to 127"),
        length: Ticks(length),
    }
}

/// A channel 10 note.
fn drum(start: u64, length: u64, key: u8, velocity: u8) -> Note {
    Note {
        start,
        length,
        channel: 10,
        key,
        velocity,
    }
}

fn swing(percent: u8, resolution: SwingResolution) -> Swing {
    Swing {
        amount: SwingAmount::new(percent).expect("50 to 75"),
        resolution,
    }
}

fn set_gate(open: &mut OpenProject, pad: PadId) {
    let settings = PadSettings {
        trigger_mode: TriggerMode::Gate,
        ..PadSettings::default()
    };
    open.apply(Edit::SetPadSettings { pad, settings })
        .expect("set the Pad Settings");
}

fn add_hits(open: &mut OpenProject, pattern: PatternId, hits: &[Hit]) {
    for &hit in hits {
        open.apply(Edit::AddHit { pattern, hit })
            .expect("add a Hit");
    }
}

#[test]
fn m3_ac_08_a_pattern_exports_as_type_1_at_960_ppq_with_mapped_swung_notes() {
    let mut open = OpenProject::new(Project::new());
    let pattern = open.project().patterns()[0].id;
    let tempo = ProjectTempo::from_tenths(935).expect("93.5 BPM");
    open.apply(Edit::SetProjectTempo(tempo)).expect("set tempo");
    let swing = swing(57, SwingResolution::Sixteenth);
    open.apply(Edit::SetSwing { pattern, swing })
        .expect("set Swing");
    let (one_shot, gate, last) = (pad(Bank::A, 1), pad(Bank::B, 3), pad(Bank::D, 16));
    set_gate(&mut open, gate);
    add_hits(
        &mut open,
        pattern,
        &[
            hit(0, one_shot, 127, 960),
            hit(240, one_shot, 64, 10),
            hit(250, last, 1, 960),
            hit(480, gate, 100, 600),
            hit(720, gate, 90, 120),
            hit(3600, gate, 80, 1000),
        ],
    );
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("Pattern 1.mid");

    let current = &open.project().patterns()[0];
    export_midi(open.project(), Exported::Pattern(current), &path).expect("export MIDI");

    let file = read_midi(&path);
    assert_eq!(file.format, 1);
    assert_eq!(file.division, 960);
    assert_eq!(file.metas.len(), 2, "two tracks");
    assert_eq!(
        file.metas[0],
        [
            // 60 000 000 / 93.5 = 641 711.23
            Meta::Tempo {
                tick: 0,
                micros: 641_711
            },
            Meta::TimeSignature {
                tick: 0,
                beats: 4,
                power: 2
            },
        ]
    );
    assert_eq!(file.notes[0], [], "track 0 holds no notes");
    assert_eq!(file.metas[1], [], "track 1 holds no tempo or meter");
    // Swing 57% at 1/16 delays odd 1/16 Steps by 0.14 × 240 = 33.6 ticks. A1 is note 36,
    // B3 is 36 + 16 + 2 = 54 and D16 is 36 + 48 + 15 = 99. One-shot Pads last one 1/16,
    // Gate Pads their Hit's length, past the Pattern's end too, but a note ends where the
    // next one of its Pad starts: B3's first, 600 ticks long, ends at 754.
    assert_eq!(
        file.notes[1],
        [
            drum(0, 240, 36, 127),
            drum(250, 240, 99, 1),
            drum(274, 240, 36, 64),
            drum(480, 274, 54, 100),
            drum(754, 120, 54, 90),
            drum(3634, 1000, 54, 80),
        ]
    );
}

#[test]
fn m3_ac_08_the_song_exports_a_time_signature_at_each_pattern_boundary() {
    let mut open = OpenProject::new(Project::new());
    open.apply(Edit::CreatePattern).expect("create a Pattern");
    let [four_four, seven_eight] = [0, 1].map(|index| open.project().patterns()[index].id);
    let edits = [
        Edit::SetTimeSignature {
            pattern: seven_eight,
            time_signature: TimeSignature::SevenEight,
        },
        Edit::SetPatternBars {
            pattern: seven_eight,
            bars: Bars::new(2).expect("1 to 4"),
        },
        Edit::SetSwing {
            pattern: seven_eight,
            swing: swing(66, SwingResolution::Eighth),
        },
        Edit::AddSongEntry(SongEntry {
            pattern: seven_eight,
            repeats: Repeats::new(2).expect("1 to 99"),
        }),
        Edit::AddSongEntry(SongEntry {
            pattern: four_four,
            repeats: Repeats::new(1).expect("1 to 99"),
        }),
    ];
    for edit in edits {
        open.apply(edit).expect("edit the Project");
    }
    let (kick, snare) = (pad(Bank::A, 1), pad(Bank::A, 2));
    set_gate(&mut open, snare);
    add_hits(
        &mut open,
        seven_eight,
        &[
            hit(480, kick, 100, 1),
            hit(3360, snare, 70, 200),
            hit(3840, kick, 50, 1),
        ],
    );
    add_hits(&mut open, four_four, &[hit(240, snare, 30, 100)]);
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("Song.mid");

    export_midi(open.project(), Exported::Song, &path).expect("export MIDI");

    let file = read_midi(&path);
    assert_eq!((file.format, file.division), (1, 960));
    // Two bars of 7/8 are 6 720 ticks, so the 4/4 Pattern starts at 13 440.
    assert_eq!(
        file.metas[0],
        [
            Meta::Tempo {
                tick: 0,
                micros: 500_000
            },
            Meta::TimeSignature {
                tick: 0,
                beats: 7,
                power: 3
            },
            Meta::TimeSignature {
                tick: 13_440,
                beats: 4,
                power: 2
            },
        ]
    );
    // Swing 66% at 1/8 delays odd 1/8 Steps of each bar by 0.32 × 480 = 153.6 ticks: 480
    // and 3 840 (480 into bar 2), not 3 360, the first beat of bar 2.
    assert_eq!(
        file.notes[1],
        [
            drum(634, 240, 36, 100),
            drum(3360, 200, 37, 70),
            drum(3994, 240, 36, 50),
            drum(7354, 240, 36, 100),
            drum(10_080, 200, 37, 70),
            drum(10_714, 240, 36, 50),
            drum(13_680, 100, 37, 30),
        ]
    );
}
