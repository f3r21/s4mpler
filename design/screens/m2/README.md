# M2 screens

The M2 mockups the maintainer approved on 2026-12-13 (spec #78), exported as images. They are the layout reference for the M2 UI tickets: which panels the Play View has once it sequences, where each sits, in what order, and how much room it takes.

| File | Shows |
|---|---|
| `play-view.png` | The Play View with the sequencer: the transport bar under the header (Play/Stop, Overdub, Position, Tempo, Metronome with its volume, Quantize); the Pattern list on the left with New, Duplicate, Rename and Delete; the 16 Pads of the current Bank, whose Bank buttons carry a marker when that Bank has Hits in the Pattern; the right panel switched to Grid (Bars, Time Signature, Swing, one row per Pad, the velocity lane of the selected Pad, the gesture legend); the Song strip at the bottom; the shortcut bar and the output status. |
| `sequencer-states.png` | The four transport states (stopped, Count-in, playing, recording); the anatomy of a Grid row (a Hit, a Gate Hit with its length, an off-grid Hit, the playhead); the Pattern list states (current, playing, queued with NEXT); the Song Entry states; the Bank marker; and the status bar messages. |

## Decisions approved with them

1. The Pads stay on the left and one right panel switches between Grid and Pad Settings (`G`). The M1 Pad Settings panel is unchanged.
2. The transport bar sits under the header: Play/Stop (Space), Overdub (Return), Position, Tempo, Metronome (`M`) with its volume, Quantize.
3. The Pattern list sits on the left: New, Duplicate, Rename, Delete, and a NEXT tag on a queued Pattern.
4. Grid gestures: clicking a Step adds or removes a Hit at velocity 100; dragging a Hit up or down sets its velocity; dragging its right edge sets its length on Gate Pads; Shift makes either fine. A velocity lane for the selected Pad sits under the Grid.
5. The Song strip sits at the bottom: Song Entries as blocks, Add the current Pattern, move left or right, repeats down or up, Remove, Play Song, Play from Entry.
6. A Bank button carries a 4 px marker when that Bank has Hits in the current Pattern.

## How to use them

- Take layout from the images and every value from `s4mpler-ui` (the active Kit and `design/tokens.json`). Never sample a colour or measure a size from a picture.
- Where an image, a component guideline and spec #78 disagree, the spec wins, then the guideline (AGENTS.md). Flag the mismatch on the ticket. Spec #78 and its notes were written before these images, so read them first.
- The data in the images (Pattern names, Hits, values) is made up for the mockup.
- They were drawn in HTML, so text metrics and antialiasing differ from egui. Match structure, grouping and spacing, not pixels; approved snapshots are the pixel reference.

The images were exported from the private design canvas named in `design/README.md`. When a screen changes there, the images here are replaced in the same commit as any spec change.

Throwaway line for #165: never merged.
