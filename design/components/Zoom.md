# Zoom

A magnified part of the shown Source, centred on the selected Chop, where Chop edges are dragged.

**Anatomy.** Time ruler in `value` 10 px `text-4`, its times at least 80 px apart (`zoom-ruler-spacing`); a `readout` well; waveform in `wave-idle`; the selected Chop's range tinted 10 % (`zoom-tint`) with its Pad colour and drawn in the bright tone; other Chops in view in their `-dim` tones; the selected range, if any, tinted 10 % (`selection-tint`) with `text` between 1 px `text-2` edges, as in the Overview; 2 px edges in the Pad colour with 14 × 18 px (`zoom-tab-w` × `zoom-tab-h`) grab tabs (start at the top, end at the bottom); the `signal` playhead.

**States.** Rest; focused (2 px `focus` ring, 2 px offset) around the well or the grab tab that has the focus.

**Behaviour.** Click sets the playhead; drag across selects a range, which Return or Make Chop turns into a Chop; drag a tab moves that edge, snapping to the nearest zero crossing within 5 ms while Snap is on; pinch or ⌥-scroll zooms down to single samples; scroll pans. The view shows the Chop with one Chop-length of margin on each side when a Chop is selected. Its well is 250 px tall (`zoom-h`) unless the view gives it the height it has left (at least 160 px with the ruler, `zoom-min-h`: it is the main editing surface), so the Chop View fits the window. While the Zoom or an edge tab has keyboard focus, Space and Return keep their actions in the Chop View (play, Make Chop), since a key press says no place in the waveform; the arrows move the focus.

**egui.** Pyramid level chosen per frame; at sample zoom read samples directly and draw them as a line with dots. Edge tabs are their own interactive rects with AccessKit names ("Chop A4 start").
