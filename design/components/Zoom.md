# Zoom

A magnified part of the shown Source, centred on the selected Chop, where Chop edges are dragged.

**Anatomy.** Time ruler in `value` 10 px `text-4`; a `readout` well; waveform in `wave-idle`; the selected Chop's range tinted 10 % with its Pad colour and drawn in the bright tone; other Chops in view in their `-dim` tones; 2 px edges in the Pad colour with 14 × 18 px grab tabs (start at the top, end at the bottom); the `signal` playhead.

**Behaviour.** Click sets the playhead; drag across selects a range; drag a tab moves that edge, snapping to the nearest zero crossing within 5 ms while Snap is on; pinch or ⌥-scroll zooms down to single samples; scroll pans. The view shows the Chop with one Chop-length of margin on each side when a Chop is selected.

**egui.** Pyramid level chosen per frame; at sample zoom read samples directly and draw them as a line with dots. Edge tabs are their own interactive rects with AccessKit names ("Chop A4 start").
