# Spec: M3 Export

## Problem Statement

Beats made in s4mpler stay inside it. The producer needs to finish them in a DAW, share them, or reuse the Chops in other samplers.

## Solution

An Export window writes four kinds of output from the current Pattern or the Song: a Mixdown with Master FX, Stems per used Pad without Master FX, Chop Files with an SFZ map, and a MIDI file. All audio comes from the same offline render the tests use, so exports match playback.

Mockups: the Export window is approved before its UI ticket is cut. Link: _(added when approved)_.

## User Stories

1. As a producer, I want to export the current Pattern or the Song as one WAV with Master FX, so that I can share the beat.
2. As a producer, I want the Mixdown to include the tail of reverb and delay, so that it doesn't cut off.
3. As a producer, I want one WAV per used Pad, all the same length and starting together, so that I can mix the beat in a DAW.
4. As a producer, I want Stems without Master FX, so that I can apply my own effects in the DAW.
5. As a producer, I want each Chop as its own WAV plus an SFZ file that maps them with their Pad Settings, so that I can play my kit in other samplers.
6. As a producer, I want the Pattern or Song as a MIDI file with tempo and Time Signatures, so that I can re-sequence it in a DAW.
7. As a producer, I want to choose 24-bit, 16-bit with dither or 32-bit float WAV, so that the files suit where they go.
8. As a producer, I want to choose the destination folder and get readable file names, so that I find the files later.
9. As a producer, I want export to run without freezing the app and to be cancellable, so that long Songs don't block me.
10. As a producer, I want an error message if writing fails, so that I don't think a broken export worked.

## Implementation Decisions

- Export renders offline with the engine at the engine's current sample rate, never through the audio device; playback can continue during an export.
- WAV formats: 24-bit integer (default), 16-bit integer with TPDF dither, 32-bit float. Sample rate = engine rate.
- Mixdown of a Pattern: one pass of the Pattern. Mixdown of the Song: the whole Song. After the end of the exported material (the end of the pass, or of the Song's last entry), rendering continues until the output stays below −90 dBFS for 100 ms, at most 10 s.
- The exported material ends as the Song ends by itself (M2): looping Voices and Voices of Gate Pads enter release, and the other Voices play out.
- Master FX arrives in M6. Until then, the Mixdown goes through an empty Master FX chain and equals the Mixdown with Master FX bypassed; M6-AC-11 adds the effects.
- Stems: one file per Pad that has at least one Hit in what is exported, rendered with that Pad alone and Master FX bypassed. All Stems have the same length: that of the Mixdown rendered with Master FX bypassed, tail included. Names: `<Bank><Pad>-<chop-name>.wav`, e.g. `A07-chop-07.wav`, with the Pad number zero-padded so that the files sort in Pad order.
- Chop Files: one WAV per Chop with the raw Chop audio at the Source's sample rate, before any Pad Setting, named `<Bank><Pad>-<chop-name>.wav`, and one `<project-name>.sfz`. Each region uses `sample`, `key` (36 + Bank index × 16 + Pad index, Bank A Pad 1 = 36), `pitch_keycenter`, `volume`, `pan`, `transpose`, `tune`, `ampeg_attack`, `ampeg_release`, `fil_type` (`lpf_2p` or `hpf_2p`), `cutoff`, `resonance` (none of the three when the Pad's filter is Off), `loop_mode` (`one_shot` for One-shot without loop, `no_loop` for Gate without loop, `loop_continuous` for loop), `direction=reverse` when reversed, and `group` and `off_by` for Choke Groups. Mono Pads get `polyphony=1`.
- MIDI: Standard MIDI File type 1, 960 PPQ; track 0 holds tempo and Time Signature meta events (one per Pattern boundary in Song exports); track 1 holds every Hit as a note on channel 10, note = 36 + Bank index × 16 + Pad index, velocity = Hit velocity, length = Gate length or one 1/16 for One-shot Pads. Swing is applied to note positions: each Hit's swung position is rounded to the nearest 960-PPQ tick, ties to the later tick.
- Chop names default to `chop-NN` by Pad number in the Bank; renaming Chops is not in v1, so names are stable.
- Export runs on a background thread with progress and cancel; cancelling deletes partial files.

## Acceptance Criteria

- **M3-AC-01** WHEN a Pattern Mixdown is exported, ITS AUDIO before the tail SHALL equal the offline render of one pass of the Pattern with Master FX, sample for sample for 32-bit float.
- **M3-AC-02** WHEN a Mixdown is exported, THE FILE SHALL continue after the end of the exported material (the end of the pass, or of the Song's last entry) until the output stays below −90 dBFS for 100 ms, or for at most 10 s.
- **M3-AC-03** WHEN the Song is exported as a Mixdown, ITS LENGTH before the tail SHALL equal the sum of each Song Entry's Pattern length times its repeats at the Project Tempo, within one frame.
- **M3-AC-04** WHEN Stems are exported, THERE SHALL be one file per Pad with at least one Hit, all as long as the Mixdown rendered with Master FX bypassed (tail included), and their sum SHALL equal the Mixdown rendered with Master FX bypassed, within 1e-5 maximum absolute difference for 32-bit float.
- **M3-AC-05** WHEN 16-bit export is chosen, THE APP SHALL apply TPDF dither; WHEN 24-bit or 32-bit float is chosen, IT SHALL NOT dither.
- **M3-AC-06** WHEN Chop Files are exported, EACH WAV SHALL contain exactly the Chop's frames from its Source at the Source's sample rate.
- **M3-AC-07** WHEN Chop Files are exported, THE SFZ SHALL contain one region per Chop with the opcodes and values listed in Implementation Decisions, and SHALL parse without errors in an SFZ parser run in CI (any tool allowed by ADR-0008).
- **M3-AC-08** WHEN MIDI is exported, THE FILE SHALL be type 1 at 960 PPQ with tempo and Time Signature events, and every Hit SHALL appear as a note with the mapped note number, its velocity, its swung position rounded to the nearest tick (ties to the later tick) and its length.
- **M3-AC-09** WHILE an export runs, THE UI SHALL stay responsive (NFR-3) and show progress, and WHEN the user cancels, THE APP SHALL stop and delete the partial files.
- **M3-AC-10** IF writing a file fails, THEN THE APP SHALL stop the export, delete partial files and show the path and the reason.
- **M3-AC-11** WHEN the export folder already holds a file with the same name, THE APP SHALL ask before overwriting.

## Testing Decisions

- Project and Export (seam 3): every export kind on generated Projects; WAV headers and samples read back and compared with offline renders; MIDI parsed back and compared event by event with the Pattern; SFZ parsed and compared region by region.
- Engine offline render (seam 1) is the oracle for Mixdowns and Stems.
- App with simulated device (seam 4): the Export window flow, cancel, overwrite prompt; snapshot for approval.
- Verification ticket: from this spec only, export a two-entry Song with a 7/8 Pattern, Swing and Choke Groups as all four kinds and check them against each other (Stems sum, MIDI timing against Mixdown onsets, SFZ against Pad Settings).

## Out of Scope

Formats other than WAV, MIDI and SFZ (MP3, FLAC, AIFF, Ableton Live Sets, hardware sampler formats), stem separation, normalisation, sample-rate choice at export.

## Further Notes

The SFZ `direction=reverse` and `off_by` opcodes are SFZ v2 / ARIA extensions; some players ignore them. The export still writes them.
