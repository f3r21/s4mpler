# Overview

The waveform of the whole shown Source, with a coloured marker under the range of each of its Chops.

**Anatomy.** A `readout` well, 60 px tall (`overview-h`); the waveform in `wave-idle`; a 3 px marker (`overview-marker-h`) per Chop along the bottom (bright for the selected Chop, `-dim` otherwise; overlapping markers stack upward); a 1 px `text-3` frame showing the Zoom's range; the selected range, if any, tinted 10 % (`selection-tint`) with `text` between 1 px `text-2` edges; the `signal` playhead.

**States.** Rest; focused (2 px `focus` ring, 2 px offset).

**Behaviour.** Click sets the playhead. Drag across selects a range (it stays selected until it becomes a Chop or another Source is shown, and the Zoom shows it too); Return or Make Chop turns it into a Chop. Drag the Zoom frame to move the Zoom; a narrow frame can be taken up to 4 px (`zoom-frame-grab`) either side of its middle. While the Overview has keyboard focus, Space and Return keep their actions in the Chop View (play, Make Chop), since a key press says no place in the waveform; the arrows move the focus.

**egui.** One mesh from the coarsest pyramid level that has at least one bucket per pixel; markers and frame painted on top.
