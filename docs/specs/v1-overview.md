# s4mpler v1: overview

This is the living, what-level description of v1. Milestone specs (one GitHub issue each, drafted in this folder) carry the detail and the acceptance criteria. When a milestone changes behaviour described here, update this file in the same PR.

## Product

A standalone macOS app for making beats from sampled audio, in the spirit of the Roland SP-404 and Koala Sampler. The user imports or records **Sources**, cuts them into **Chops** in the **Chop View**, plays them on 64 **Pads** (4 **Banks** of 16) from the computer keyboard, records and edits **Patterns** in the **Play View**, chains them into a **Song**, applies **Master FX**, and exports **Mixdowns**, **Stems**, **Chop Files** and MIDI.

Primary user: a producer who digs for samples and builds beats on a Mac, keyboard first.

## Milestones

Each milestone ends in something the maintainer can open and use. Order: walking skeleton and risk spikes first, then dependency and value.

| ID | Name | Delivers |
|---|---|---|
| M0 | Walking skeleton | CI, bundle, one key plays a sound, both test harnesses, RT guard, Claude review of pull requests, two spikes (system audio, Signalsmith FFI) |
| M1 | Chops | Import, Chop View (three panels), several Sources, manual and tap chopping, 64 Pads with Pad Settings, Projects, undo/redo, `s4mpler-ui` and the component gallery |
| M2 | Sequencer | Overdub with Quantize, Grid editing, Patterns, Time Signatures, Swing, Metronome, Count-in, Song |
| M3 | Export | Mixdown, Stems, Chop Files with SFZ, MIDI |
| M4 | Recording | Input Recording, System Recording, Resample |
| M5 | Analysis and stretch | Source Tempo, Source Key, Sync to BPM |
| M6 | Master FX | Filter, bitcrusher, compressor, delay, reverb |
| M7 | Kits | Four bundled Kits, interchangeable Kit Parts (Shell, Caps, Pad Set, Lights, Display), Kit editor, `.s4kit` import and export, per-Project Pad Colors |

Before the first UI ticket of a milestone is cut, its screens exist as mockups approved by the maintainer; the spec links them.

## Out of scope for v1

Plugin formats (ADR-0001); stem separation (ADR-0009); MIDI input, MIDI output and external sync (MIDI clock, Ableton Link); automatic chopping by transients and chopping into equal divisions or a BPM grid; per-Pad effects and effect sends; a light theme; languages other than English; Intel Macs and macOS before 14.6 (ADR-0004); Windows and Linux; notarization and the Mac App Store (ADR-0003); Sources longer than 15 minutes and streaming audio from disk.

## Non-functional targets

Each target is checked automatically on the CI runner (GitHub-hosted macOS, Apple Silicon) unless marked otherwise.

- **NFR-1 Trigger latency.** A **Voice** starts in the first audio buffer the engine renders after it receives a Pad key event. The default buffer is 128 frames, which keeps press-to-sound under 10 ms at 48 kHz on the built-in output (device latency itself is not measured in CI).
- **NFR-2 Audio headroom.** With 64 Voices sounding and all Master FX on, rendering one 128-frame buffer takes at most 25% of its real-time duration at the 99th percentile, measured over 10 minutes of offline render. On the CI runner, the check always renders the same 10 minutes 3 times, takes the fastest of the 3 times of each buffer, and checks the 99th percentile of those (#85).
- **NFR-3 UI frame time.** While a 15-minute Source is shown and playing, building and tessellating one UI frame takes at most 16.7 ms at the 95th percentile (60 fps).
- **NFR-4 Import time.** A 15-minute, 44.1 kHz stereo MP3 becomes playable from its Chops within 3 s of the import starting. Analysis may finish later in the background. On the CI runner, the check takes the fastest of 3 imports, each into a fresh app and Project (#50).
- **NFR-5 Memory.** Sources are held in memory as 32-bit float. When the Sources of a Project add up to more than 2 GB, the app warns the user.
- **NFR-6 Crash safety.** The app writes a recovery copy of the open Project every 60 s; reopening a Project offers the recovery copy when it is newer than the saved one. On launch, the app offers to restore the newest untitled Project that has a recovery copy.

## Cross-cutting decisions

### Audio

- The engine runs at the output device's sample rate. Each Source is converted to that rate when loaded (and again if the device rate changes); the original file stays untouched in the Project.
- At most 64 Voices sound at once. When a 65th is needed, the oldest Voice already in release is stopped; if none is in release, the oldest Voice is stopped. The stolen Voice fades out over 2 ms and may keep sounding for that fade on top of the 64.
- Offline renders used by tests and Exports run at the engine's current rate, which defaults to 48 kHz.

### Pads and keyboard

- Pad keys mirror the on-screen 4×4 grid, Pad 1 at the top left:

  ```
  1 2 3 4      Pads  1  2  3  4
  Q W E R      Pads  5  6  7  8
  A S D F      Pads  9 10 11 12
  Z X C V      Pads 13 14 15 16
  ```

- Keys are matched by physical position (the US QWERTY labels above), so the grid stays the same on any keyboard layout.
- Clicking a Pad on screen selects it and plays it. The keyboard plays with velocity 100 of 127.
- Every Pad position has one of 16 fixed colors, the same in every Bank; the Pad, its Chop's Chop Strip entry and its Overview marker all use it. The palette is `pad-01` … `pad-16` in `design/tokens.json`.
- Other keys: ← and → switch Bank (A to D, no wrap); ⌘1 shows the Play View and ⌘2 the Chop View, also while a text field has focus; Tab and ⇧Tab move keyboard focus through the controls, and while a control has focus, Space and Return press it (on the Overview and the Zoom they keep their actions) and the arrows change it or move the focus instead of switching Bank, until Esc takes the focus away (the Pad keys still play); Space starts and stops playback (in the Chop View, playback of the shown Source); T is Tap Chopping; Return toggles Overdub in the Play View and, in the Chop View, turns the selected range into a Chop; ⇧ + a Pad key stops that Pad; M toggles the Metronome; G switches the right panel of the Play View between the Grid and the Pad Settings; ⌘N, ⌘O, ⌘S, ⇧⌘S are new, open, save, save as; ⌘I imports a Source; ⌘E opens Export; ⌘Z and ⇧⌘Z undo and redo; ⌘, opens Settings.

### Limits

- A Source lasts at most 15 minutes. A Project may hold any number of Sources, within NFR-5.
- 64 Pads, so at most 64 Chops per Project.
- 99 Patterns per Project, 1 to 4 bars each; 256 Song Entries per Song.

### Project, history, settings

- Project format: ADR-0006. Recovery copies live inside the Project folder. An untitled Project lives in `~/Library/Application Support/s4mpler/Untitled/` until it is saved; its folder is deleted when it is closed without a crash, and on launch when it has no recovery copy. One whose recovery copy can't be read goes to the Trash, unless a newer version of s4mpler wrote it.
- Undo and redo cover every edit of the Project (Sources, Chops, Pad Settings, Patterns, Song, Master FX, Project Tempo), 200 levels deep. Playback, Recording in progress and app settings are not undoable.
- App settings (output device, input device, buffer size 64/128/256/512, sample rate, active Kit, follow macOS Increase Contrast) live in `~/Library/Application Support/s4mpler/settings.json`, outside any Project.

### Look

- Dark theme only, direction A · Instrument (ADR-0012): near-black surfaces, waveforms in recessed readouts, B612 and B612 Mono, 2 px corners, amber only for what is live, each Chop drawn in its Pad's color. English UI. Every value comes from `design/`, through the active Kit; from M7 the user can change Kits and their parts (ADR-0013).

## Module map (initial)

Crates are created when their first ticket needs them. Each is a deep module with a small interface.

- `s4mpler-engine`: real-time playback. Voices, Pad Settings, Choke Groups, the sequencer clock and Hit scheduling, Metronome, Master FX, the Resample tap, and offline render. No I/O, no UI, no device code.
- `s4mpler-project`: the domain model, every edit as an undoable command, serialization and schema migrations.
- `s4mpler-media`: decoding (Symphonia), sample-rate conversion (rubato), the min/max peak pyramid behind the three waveform views, and the WAV, SFZ and MIDI writers.
- `s4mpler-analysis`: Source Tempo and Source Key detection.
- `s4mpler-stretch`: Signalsmith Stretch, through FFI first (the only crate with C++).
- `s4mpler-ui`: the active Kit (ADR-0013) loaded from `kit.json`, turned into an `egui::Style` and part settings, the bundled fonts, and every custom widget (ADR-0012). No audio, no Project types.
- `s4mpler-gallery`: the component gallery, native and web, one story per widget state; its stories are the seam-5 snapshots.
- `s4mpler-app`: the eframe app: views, keyboard map, audio device handling through cpal, Recording, settings and the menu bar.
- `xtask`: build, test, bundle, sign, bless and release commands.

The UI sends commands to the engine through a lock-free queue and reads its state (playhead, sounding Voices, meters) from atomics or a triple buffer, per ADR-0005.

## Distribution

GitHub Releases carry `s4mpler-<version>-macos-arm64.zip` with the ad-hoc signed app. The README explains "Open Anyway" and building from source (ADR-0003).
