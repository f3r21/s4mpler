# Spec: M1 Chops

## Problem Statement

A producer who digs for samples needs to load several recordings, find the parts worth keeping, cut them into Chops quickly, and play them from the keyboard while shaping each one's sound, without losing work. Today s4mpler plays one fixed sound.

## Solution

Sources can be imported from common audio formats. The Chop View shows the shown Source in three panels (Chop Strip, Overview, Zoom) as in the reference image. Chops are made by selecting ranges or by Tap Chopping, and each lands on a Pad. 64 Pads in four Banks play from the keyboard or a click, and each has its full Pad Settings except Sync to BPM (M5). Work lives in self-contained Projects with undo and redo.

Mockups: the Chop View and the Pad area of the Play View are designed and approved before UI tickets are cut. Link: https://claude.ai/artifact/KpQNkZ6HCjrFNmb5NjipSG (maintainer's design canvas). Approved by the maintainer on 2026-12-07: the Chop View, the Pad area of the Play View, the Pad palette, the layout decisions below and visual direction A · Instrument. Everything visual follows `design/` (ADR-0012).

## User Stories

1. As a producer, I want to import WAV, AIFF, FLAC, MP3, AAC/M4A and ALAC files, so that I can sample from any record I have.
2. As a producer, I want to drag files onto the window to import them, so that importing is fast.
3. As a producer, I want to import several Sources into one Project, so that one beat can mix material from different records.
4. As a producer, I want a list of the Project's Sources and to pick which one the Chop View shows, so that I can move between records.
5. As a producer, I want to see the whole shown Source in the Overview with a colored marker for each of its Chops, so that I know where every Chop came from.
6. As a producer, I want the Zoom to show the selected Chop's area, highlighted, so that I can edit it precisely.
7. As a producer, I want to zoom and scroll the Zoom down to individual samples, so that I can place boundaries exactly.
8. As a producer, I want the Chop Strip to show a small waveform of each Chop of the shown Source in its Pad's color, so that I can see them all at once.
9. As a producer, I want to select a range in the Overview or the Zoom and turn it into a Chop, so that I can cut by hand.
10. As a producer, I want to drag a Chop's start and end in the Zoom, so that I can fix its boundaries.
11. As a producer, I want boundaries to snap to the nearest zero crossing unless I turn snapping off, so that Chops don't click.
12. As a producer, I want to play the shown Source with Space and press T to mark boundaries while it plays, so that I can chop in time with the music.
13. As a producer, I want each new Chop to land on the next empty Pad, so that I can play it right away.
14. As a producer, I want to move a Chop to another Pad, swap two Pads, and delete a Chop, so that I can organise my kit.
15. As a producer, I want to play Pads with `1 2 3 4 / Q W E R / A S D F / Z X C V`, so that the keyboard works like a pad grid.
16. As a producer, I want to switch between Banks A to D with ← and →, so that I can reach all 64 Pads.
17. As a producer, I want clicking a Pad to select it and play it, so that I can audition while editing.
18. As a producer, I want each Pad's volume, pan, tune (semitones and cents), attack, release, filter, reverse and loop, so that I can shape each Chop.
19. As a producer, I want to choose per Pad between One-shot and Gate, so that some sounds play out and others stop when I let go.
20. As a producer, I want to choose per Pad between Mono and Poly, so that fast repeats either restart or layer.
21. As a producer, I want Choke Groups, so that an open hi-hat Chop is cut by a closed one.
22. As a producer, I want the Pad, its Chop Strip entry and its Overview marker in the same color, so that I connect them at a glance.
23. As a producer, I want to undo and redo any edit, so that I can experiment freely.
24. As a producer, I want to save a Project as a folder that keeps copies of its Sources, so that it still opens after I move or share it.
25. As a producer, I want the app to keep a recovery copy every minute, so that a crash costs me at most a minute.
26. As a producer, I want a warning when Sources exceed 2 GB in memory and a clear refusal for Sources longer than 15 minutes, so that the app stays responsive.
27. As a producer, I want to choose the output device and buffer size in Settings, so that I control latency.
28. As a producer, I want clear messages when a file can't be imported, so that I know why.

## Implementation Decisions

- New crates: `s4mpler-project`, `s4mpler-media`, `s4mpler-ui` and `s4mpler-gallery` (module map in `v1-overview.md`, ADR-0012).
- Every widget of these screens is built once in `s4mpler-ui` from `design/tokens.json` and the guidelines in `design/components/`, with one gallery story per state its guideline lists.
- Kit foundation (ADR-0013): at startup `s4mpler-ui` loads `design/kits/instrument/kit.json` (format 1, defined in `m7-kits.md`) as the active Kit. Every widget reads its colours and part settings from the active Kit, never from `tokens.json` directly, and `s4mpler-ui` can replace the active Kit at runtime. M1 paints only Instrument's variants (flat matte caps, opaque Pads, square lights without glow, the Instrument Display); other variants are parsed, kept, and painted as Instrument's until M7, with one log line.
- Decoding through Symphonia for every listed format; DRM-protected files are refused with a message. Decoded audio is held as 32-bit float at the Source's own rate; a converted copy at the engine rate feeds playback (rubato), rebuilt if the device rate changes.
- Mono Sources are played on both channels; sources with more than two channels are refused in v1.
- The three waveform views read one min/max peak pyramid per Source, built in the background; at the finest zoom the Zoom reads samples directly. Nothing in the UI thread reads raw samples except at sample-level zoom.
- Chop boundaries are stored in Source frames (CONTRIBUTING.md). Snap moves a boundary to the nearest zero crossing within 5 ms; if there is none, the boundary stays.
- Chop assignment: a new Chop goes to the selected Pad if it is empty, otherwise to the next empty Pad of the current Bank in Pad order, then the following Banks. When all 64 Pads hold Chops, creating a Chop fails with a message.
- In the Chop View, clicking the Overview or the Zoom sets the playhead; Space plays the shown Source from the playhead and stops it, leaving the playhead where playback stopped.
- Tap Chopping: the first T press while the Source plays sets a start; every later press ends the current Chop and starts the next; stopping playback ends the last Chop at the playhead. Taps snap like manual boundaries.
- Overlapping Chops are allowed; the Overview draws overlapping markers stacked.
- Pad Settings ranges (defaults in brackets): volume −∞ to +6 dB [0 dB]; pan L100 to R100 [C]; tune −24 to +24 semitones [0] and −100 to +100 cents [0]; attack 0 to 2 s [0]; release 0 to 5 s [0]; filter off / low-pass / high-pass [off], cutoff 20 Hz to 20 kHz [20 kHz], resonance 0 to 100% [0]; reverse [off]; loop [off]; Trigger Mode [One-shot]; Voice Mode [Mono]; Choke Group 0 to 8 [0 = none].
- Repitch uses 4-point Hermite interpolation; playback rate = 2^(semitones/12 + cents/1200) times the Source-rate-to-engine-rate ratio.
- Envelope: linear attack from 0 to full; linear release from the current level to 0. There is no decay or sustain.
- Filter: 12 dB/oct state-variable filter (topology-preserving transform), per Voice. Resonance maps linearly from 0% = Q 0.707 (Butterworth) to 100% = Q 10.
- Loop: the Chop repeats from its start to its end (from end to start when reversed) with a 10 ms equal-power crossfade at the joint. In Gate mode a looping Pad loops until released, then releases; in One-shot mode a looping Pad loops until it is stopped by a Choke Group, by Mono restart, or by pressing the same key with Shift.
- Gate: releasing the key starts the release stage. One-shot: releasing the key has no effect.
- Mono: pressing a sounding Pad stops its Voice with a 2 ms fade and starts a new one. Poly: each press adds a Voice. Choke Group: starting a Pad stops, with a 2 ms fade, every sounding Voice of the other Pads in its group.
- Every Project edit is a command in `s4mpler-project` with do and undo; the history holds 200 commands. Loading a Project clears history.
- Project format per ADR-0006; `project.json` holds Sources (file name, content hash, sample rate, channels, length), Chops, Pad Settings per Bank and Pad, and app-independent metadata. Recovery copy: `.recovery/project.json` inside the Project folder.
- Opening a Project whose Source file is missing or whose hash differs refuses to open that Source, shows which one, and keeps the rest editable.
- Settings window: output device, buffer size (64/128/256/512, default 128), sample rate offered by the device.
- Pad Settings are edited in the Play View only. The Chop View shows the 16 Pads of the current Bank in compact form, for auditioning and for moving Chops, and a Selected Chop panel with the Chop's start, end and length in time and in Source frames.
- In the Chop View, Return turns the selected range into a Chop; a "Make Chop" button does the same and is disabled while nothing is selected. Snap to zero crossing is a toggle in the Chop View toolbar with no shortcut. Deleting a Chop is a button in the Selected Chop panel with no shortcut.
- Dragging a Pad onto another Pad moves its Chop and Pad Settings there when the target is empty, and swaps the two Pads' Chops and Pad Settings when it is not. The "Move to Pad…" button in the Selected Chop panel does the same for a Pad in any Bank.

## Acceptance Criteria

- **M1-AC-01** WHEN the user imports a WAV, AIFF, FLAC, MP3, AAC/M4A or ALAC file of up to 15 minutes, THE APP SHALL add it to the Project as a Source and copy the file into the Project's `sources/` folder.
- **M1-AC-02** IF an imported file is longer than 15 minutes, has more than two channels, is DRM-protected or can't be decoded, THEN THE APP SHALL refuse it and show a message naming the file and the reason.
- **M1-AC-03** WHEN a 15-minute, 44.1 kHz stereo MP3 is imported, ITS SOURCE SHALL be playable within 3 s of the import starting (NFR-4).
- **M1-AC-04** WHEN files are dropped on the window, THE APP SHALL import each as with ⌘I.
- **M1-AC-05** WHILE a Source is shown, THE OVERVIEW SHALL draw its whole waveform and one marker per Chop of that Source, spanning the Chop's range in its Pad's color.
- **M1-AC-06** WHEN a Chop is selected, THE ZOOM SHALL show the Chop's range with margins and highlight it, and THE CHOP STRIP SHALL mark it as selected.
- **M1-AC-07** WHEN the user selects a range in the Overview or the Zoom and confirms it as a Chop with Return or the Make Chop button, THE APP SHALL create a Chop with that range on the Pad given by the assignment rule.
- **M1-AC-08** WHILE snapping is on, WHEN a boundary is placed or dragged, THE APP SHALL move it to the nearest zero crossing within 5 ms, or leave it in place if there is none.
- **M1-AC-09** WHILE the shown Source plays, WHEN the user presses T n times and then stops playback, THE APP SHALL create n Chops whose boundaries are the tap positions and the stop position, in order, on consecutive Pads per the assignment rule.
- **M1-AC-10** IF all 64 Pads hold Chops, THEN creating a Chop SHALL fail with a message and SHALL leave the Project unchanged.
- **M1-AC-11** WHEN one of the 16 Pad keys is pressed, THE APP SHALL start a Voice of the corresponding Pad of the current Bank (NFR-1), and IF that Pad has no Chop, THEN nothing SHALL sound.
- **M1-AC-12** WHEN ← or → is pressed, THE APP SHALL show the previous or next Bank, not wrapping past A or D, and the Pad keys SHALL play that Bank.
- **M1-AC-13** WHEN a Pad is clicked, THE APP SHALL select it and start a Voice of it.
- **M1-AC-14** WHEN the offline render plays a Pad with each Pad Setting at a test value, THE OUTPUT SHALL match the golden file for that setting within 1e-5 maximum absolute difference, for volume, pan, tune, attack, release, both filter types, reverse and loop.
- **M1-AC-15** WHEN tune is +12 semitones, THE VOICE SHALL play the Chop at twice the speed, so a 1 s Chop lasts 0.5 s within one frame.
- **M1-AC-16** WHILE a Gate Pad is held, ITS VOICE SHALL sound, and WHEN it is released, THE VOICE SHALL enter release; WHILE a One-shot Pad sounds, releasing its key SHALL NOT change the Voice.
- **M1-AC-17** WHEN a sounding Mono Pad is pressed again, ITS VOICE SHALL fade out within 2 ms and a new Voice SHALL start; WHEN a sounding Poly Pad is pressed again, BOTH Voices SHALL sound.
- **M1-AC-18** WHEN a Pad in Choke Group g starts, EVERY sounding Voice of other Pads in group g SHALL fade out within 2 ms, and Voices outside group g SHALL be unaffected.
- **M1-AC-19** WHEN a 65th Voice is needed, THE ENGINE SHALL stop the oldest Voice in release, or, if none is in release, the oldest Voice.
- **M1-AC-20** WHEN a loop Pad plays, THE JOINT between loop passes SHALL show no discontinuity larger than the 10 ms crossfade allows, checked on a generated sine whose period doesn't divide the Chop length.
- **M1-AC-21** WHEN any edit is followed by undo, THE PROJECT SHALL equal its state before the edit, and WHEN redo follows, it SHALL equal its state after the edit, for every command type.
- **M1-AC-22** WHEN 201 edits are made, THE HISTORY SHALL undo the most recent 200.
- **M1-AC-23** WHEN a Project is saved and loaded, THE LOADED PROJECT SHALL equal the saved one, including Sources, Chops and all Pad Settings of all 64 Pads.
- **M1-AC-24** WHILE a Project is open, THE APP SHALL write a recovery copy every 60 s, and WHEN a Project with a newer recovery copy is opened, THE APP SHALL offer to restore it.
- **M1-AC-25** IF a Source file in a Project is missing or its hash differs, THEN THE APP SHALL open the rest of the Project, mark that Source as missing, and name it in a message.
- **M1-AC-26** WHEN the Sources of a Project exceed 2 GB in memory, THE APP SHALL show a warning once per Project session.
- **M1-AC-27** WHILE a 15-minute Source is shown and playing, UI frame time SHALL meet NFR-3.
- **M1-AC-28** THE PAD, its Chop Strip entry and its Overview marker SHALL use the same palette color for the Pad's position, `pad-NN` from `design/tokens.json` (the `-dim` tone when not selected).
- **M1-AC-29** WHEN the user changes the output device or buffer size in Settings, THE APP SHALL restart audio with the new setting and keep the Project unchanged.
- **M1-AC-30** WHEN Shift and a Pad key are pressed, THE APP SHALL stop every Voice of that Pad with a 2 ms fade.
- **M1-AC-31** WHEN a Pad with a Chop is dragged onto an empty Pad, THE APP SHALL move the Chop and its Pad Settings to the target and leave the source Pad empty; WHEN it is dragged onto a Pad with a Chop, THE APP SHALL swap the two Pads' Chops and Pad Settings; either edit SHALL be one undoable command.
- **M1-AC-32** WHEN every gallery story is rendered with the test Kit `kit-swap` (each colour of the Instrument Kit replaced by a distinct colour that Instrument does not use), NO pixel of any story SHALL equal a colour of the Instrument Kit.
- **M1-AC-33** WHEN `s4mpler-ui` replaces the active Kit at runtime, EVERY view SHALL use the new Kit from the next frame on, without a restart and without changing the Project.

## Testing Decisions

- Engine offline render (seam 1): every Pad Setting, Trigger Mode, Voice Mode, Choke Group and voice stealing, with generated Chops (sines, impulses, noise bursts) whose expected output is known.
- Project and Export (seam 3): save/load round trip with property-based Projects (random Sources, Chops, Pad Settings); history round trip per command; golden `project.json` for schema version 1.
- App with simulated device (seam 4): import a generated file, chop by selecting and by tapping with simulated key timing, play Pads, switch Banks, undo, save, reopen. Snapshots of the Chop View and Pad area for approval.
- Widgets in isolation (seam 5): one image snapshot per gallery story, for every component in `design/components/`.
- Performance: NFR-3 and NFR-4 as benchmarks in CI with fixed thresholds.
- Verification ticket: a fresh agent writes composite scenarios from this spec only, for example: import two Sources, tap-chop the first into 5 Chops, select-chop the second, put two Pads in one Choke Group, set one to Gate+loop+reverse, save, reopen, play a key sequence, and compare with an expected render.

## Out of Scope

Patterns and the Grid (M2), Export (M3), Recording (M4), Sync to BPM and analysis (M5), Master FX (M6), automatic chopping, MIDI.

## Further Notes

- Shift+Pad-key as "stop this Pad" is the way to stop a looping One-shot; confirmed by the maintainer on 2026-12-07.
