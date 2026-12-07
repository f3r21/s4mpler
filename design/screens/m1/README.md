# M1 screens

The M1 mockups the maintainer approved on 2026-12-07 (spec #22), exported as images. They are the layout reference for the M1 UI tickets: which panels a view has, where each sits, in what order, and how much room it takes.

| File | Shows |
|---|---|
| `chop-view.png` | The Chop View: Sources list on the left; toolbar with view switch, Project name, transport, playhead time, Tap Chop and Snap; Chop Strip; Overview; Zoom with the selected Chop, its boundary handles and Make Chop; the 16 compact Pads of the current Bank with the Bank switch; the Selected Chop panel; the shortcut bar and the output status (device, rate, buffer) at the bottom. |
| `play-view.png` | The Play View: the 16 Pads of the current Bank with waveform, length, Trigger and Voice notes, key cap and LED; the Pad Settings panel of the selected Pad, grouped as Level, Pitch, Envelope, Filter, Playback and Sync (Sync to BPM disabled until M5). The dashed area at the bottom is kept for M2 (Transport, Grid, Song). |
| `pad-palette.png` | The 16 Pad colours with their `-dim` tones, the surface and text colours, the type, and the five Pad states: empty, filled, selected, sounding, missing. |

## How to use them

- Take layout from the images and every value from `s4mpler-ui` (the active Kit and `design/tokens.json`). Never sample a colour or measure a size from a picture.
- Where an image, a component guideline and spec #22 disagree, the spec wins, then the guideline (AGENTS.md). Flag the mismatch on the ticket.
- The data in the images (file names, Chops, values) is made up for the mockup.
- They were drawn in HTML, so text metrics and antialiasing differ from egui. Match structure, grouping and spacing, not pixels; approved snapshots are the pixel reference.
- Times read `m:ss.mmm` (`0:14.557`); B612 Mono gives `:` and `.` a full cell, which is why they look spaced.

The maintainer exported these from the private design canvas named in `design/README.md`. When a screen changes there, the images here are replaced in the same commit as any spec change.
