//! The MIDI file Export: a Standard MIDI File of type 1 at 960 PPQ.

use s4mpler_engine::PatternTime;
use s4mpler_project::{Bank, Hit, PadId, Pattern, Project, Repeats, TimeSignature, TriggerMode};

/// Ticks in a quarter note, as in a Pattern.
const PPQ: u16 = 960;

/// How long the note of a One-shot Pad's Hit lasts: one 1/16.
const ONE_SHOT_LENGTH: u64 = PPQ as u64 / 4;

/// The MIDI channel of every note, 10 counted from 1.
const CHANNEL: u8 = 9;

/// The note number of Bank A Pad 1.
const FIRST_KEY: u8 = 36;

/// The MIDI note number of `pad`: 36 for Bank A Pad 1, then one more per Pad, Bank after
/// Bank, up to 99 for Bank D Pad 16.
fn midi_key(pad: PadId) -> u8 {
    let bank = match pad.bank() {
        Bank::A => 0,
        Bank::B => 1,
        Bank::C => 2,
        Bank::D => 3,
    };
    FIRST_KEY + bank * 16 + pad.number() - 1
}

/// One event of a track and its tick.
struct Event {
    tick: u64,
    /// At the same tick, note-offs come first, so a note that ends where the next one of
    /// its Pad starts ends before it.
    order: u8,
    bytes: Vec<u8>,
}

/// A note of track 1: the MIDI note of one Hit in one pass.
struct Note {
    key: u8,
    velocity: u8,
    start: u64,
    end: u64,
}

/// The MIDI file of `entries`, each a Pattern and how many times it plays, back to back,
/// at the Project Tempo of `project`.
///
/// Track 0 holds the tempo and a Time Signature at the start of each entry. Track 1 holds
/// each Hit of each pass as a note on channel 10: note number 36 + Bank index × 16 + Pad
/// index (Bank A Pad 1 is 36), the Hit's velocity, and the Hit's length on a Gate Pad or
/// one 1/16 on a One-shot Pad of `project`. A Hit starts at `swung_position` of its
/// Pattern and itself, rounded to the nearest tick, ties to the later tick: the engine
/// gives it, so the file and playback share one Swing.
///
/// A note number sounds once at a time on a channel, so a note still sounding when the
/// next Hit of its Pad starts ends there, and is left out if that is where it starts.
pub fn midi_file<'a>(
    project: &Project,
    entries: impl IntoIterator<Item = (&'a Pattern, Repeats)>,
    swung_position: impl Fn(&Pattern, &Hit) -> PatternTime,
) -> Vec<u8> {
    let tenths = u32::from(project.tempo().tenths());
    let micros = (600_000_000 + tenths / 2) / tenths;
    let mut meter = vec![meta(0, 0x51, &micros.to_be_bytes()[1..])];
    let mut notes = Vec::new();
    let mut start = 0;
    for (pattern, repeats) in entries {
        meter.push(meta(start, 0x58, &time_signature(pattern.time_signature)));
        for _ in 0..repeats.get() {
            for hit in &pattern.hits {
                // Positions are never negative: `round` takes halves to the later tick.
                let tick = start + swung_position(pattern, hit).0.round() as u64;
                let length = match project.pad(hit.pad).settings.trigger_mode {
                    TriggerMode::OneShot => ONE_SHOT_LENGTH,
                    TriggerMode::Gate => u64::from(hit.length.0),
                };
                notes.push(Note {
                    key: midi_key(hit.pad),
                    velocity: hit.velocity.get(),
                    start: tick,
                    end: tick + length,
                });
            }
            start += u64::from(pattern.length().0);
        }
    }
    notes.sort_by_key(|note| (note.key, note.start));
    let mut events = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let next = notes.get(index + 1).filter(|next| next.key == note.key);
        let end = next.map_or(note.end, |next| note.end.min(next.start));
        if end > note.start {
            events.push(Event {
                tick: note.start,
                order: 1,
                bytes: vec![0x90 | CHANNEL, note.key, note.velocity],
            });
            events.push(Event {
                tick: end,
                order: 0,
                bytes: vec![0x80 | CHANNEL, note.key, 64],
            });
        }
    }
    let end = events.iter().map(|event| event.tick).fold(start, u64::max);
    let mut file = Vec::new();
    file.extend_from_slice(b"MThd");
    file.extend_from_slice(&6_u32.to_be_bytes());
    // Type 1, two tracks.
    file.extend_from_slice(&[0, 1, 0, 2]);
    file.extend_from_slice(&PPQ.to_be_bytes());
    for track_events in [meter, events] {
        track(&mut file, track_events, end);
    }
    file
}

/// A meta event of `kind` with `data` at `tick`.
fn meta(tick: u64, kind: u8, data: &[u8]) -> Event {
    let mut bytes = vec![0xff, kind];
    vlq(&mut bytes, data.len() as u64);
    bytes.extend_from_slice(data);
    Event {
        tick,
        order: 0,
        bytes,
    }
}

/// The data of a Time Signature meta event: the beats, the power of two of the note value,
/// MIDI clocks per beat and 32nd notes per quarter note.
fn time_signature(time_signature: TimeSignature) -> [u8; 4] {
    let (beats, power) = match time_signature {
        TimeSignature::ThreeFour => (3, 2),
        TimeSignature::FourFour => (4, 2),
        TimeSignature::FiveFour => (5, 2),
        TimeSignature::SixEight => (6, 3),
        TimeSignature::SevenEight => (7, 3),
    };
    // 24 MIDI clocks to a quarter note.
    [beats, power, 96 >> power, 8]
}

/// Appends a track chunk with `events`, in tick order, and End of Track at `end`.
fn track(file: &mut Vec<u8>, mut events: Vec<Event>, end: u64) {
    events.sort_by_key(|event| (event.tick, event.order));
    events.push(meta(end, 0x2f, &[]));
    let mut chunk = Vec::new();
    let mut tick = 0;
    for event in events {
        vlq(&mut chunk, event.tick - tick);
        chunk.extend_from_slice(&event.bytes);
        tick = event.tick;
    }
    file.extend_from_slice(b"MTrk");
    let length = u32::try_from(chunk.len()).expect("a track of an Export is under 4 GB");
    file.extend_from_slice(&length.to_be_bytes());
    file.extend_from_slice(&chunk);
}

/// Appends `value` as a variable-length quantity: 7 bits a byte, most significant first.
fn vlq(bytes: &mut Vec<u8>, value: u64) {
    let mut groups = vec![(value & 0x7f) as u8];
    let mut rest = value >> 7;
    while rest > 0 {
        groups.push((rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    bytes.extend(groups.iter().rev());
}
