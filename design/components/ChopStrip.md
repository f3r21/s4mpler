# ChopStrip

The row of small waveforms of the shown Source's Chops, in Source order, each in its Pad's colour.

**Anatomy.** One `readout` entry per Chop: Pad name and length in `value` style, then the Chop's waveform. Entries are 56 px tall (`chop-strip-h`), so the Zoom keeps its 160 px (`zoom-min-h`) in the Chop View, and share the width equally up to 200 px each (`chop-strip-entry-max-w`).

**States.** Unselected (waveform in the `-dim` tone, `line` border); selected (bright tone, 1 px border in the Pad colour); focused (2 px `focus` ring, 2 px offset); playing (a 1 px `signal` playhead inside the entry).

**Behaviour.** Click selects the Chop and its Pad and moves the Zoom to it. Overlapping Chops each keep their own entry.

**egui.** Draw waveforms from the min/max peak pyramid of `s4mpler-media` as one filled mesh per entry; never read samples on the UI thread except at sample zoom.
