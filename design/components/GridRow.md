# Grid row

One Pad's row of the [Grid](Grid.md): its label, its Steps and its Hits.

**Anatomy.** `grid-row-h` tall. The label, `grid-label-w` wide and `space-1` from the Steps: `raised` box, 1 px `line` border, `radius-1`, with the Pad's name on the left and its key in `text-4` on the right, both in `value` 10 px. The name is in the Pad colour when the Pad holds a Chop, in `text-4` when it is empty. The Steps: a `raised` band in which every second beat of a bar is shaded towards `panel` (`grid-beat-shade`), with 1 px lines at each Step, faint (`grid-step-shade`), at each beat in `line` and at each bar in `edge`.

**Hit.** A block from the Hit's tick to 1 px before its end, `grid-hit-inset` from the row's top and bottom. It is filled from the bottom with the bright Pad colour up to velocity / 127 of its height, over the `-dim` tone, with a 1 px edge in the bright tone, or in `text` in the selected Pad's row. A Gate Pad's Hit is as long as its length, cut at the Pattern's end; any other is one Step long. In the selected Pad's row a Gate Hit's right edge, which drags its length, is `grid-hit-edge` wide in `text`, or half of a narrower Hit.

**States.** Empty; with Hits (low and full velocity); a Gate Hit; selected (the label filled `line` with a 1 px `text` border, the Hits edged in `text`); a Gate Hit selected (with its right edge); hover on an empty Step (the Step filled `line`); a Hit off the Grid's Steps, recorded with Quantize off or under another resolution (at its exact tick, its edge dashed in `text`, `grid-hit-dash` on and off, selected or not).

**Use.** Only inside the Grid.

**egui.** `GridRow` and `GridHit` are the Grid's inputs; the Grid paints them.
