# Overview

The waveform of the whole shown Source, with a coloured marker under the range of each of its Chops.

**Anatomy.** A `readout` well; the waveform in `wave-idle`; a 3 px marker per Chop along the bottom (bright for the selected Chop, `-dim` otherwise; overlapping markers stack upward); a 1 px `text-3` frame showing the Zoom's range; the `signal` playhead.

**Behaviour.** Click sets the playhead. Drag across selects a range; Return turns it into a Chop. Drag the Zoom frame to move the Zoom.

**egui.** One mesh from the coarsest pyramid level that has at least one bucket per pixel; markers and frame painted on top.
