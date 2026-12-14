# Grid

The current Pattern as rows of Pads and columns of Steps, where Hits are added and removed.

**Anatomy.** A ruler over 16 [Grid rows](GridRow.md), one per Pad of the current Bank, `grid-row-gap` apart. The ruler has a tick and a `bar.beat` number in `value` 10 px at every beat: bars show the bar alone (`1`, `2`) in `text-2`, the other beats (`1.2`) in `text-4`; where beats are too narrow for their numbers, only bars have them. One column per Step of the Quantize resolution, 1/16 while Quantize is off, over the Pattern's length; where a bar is not a whole number of Steps (7/8 at 1/4), the Pattern's last Step is cut at its end. The playhead is a 2 px `signal` line across every row, only while the Pattern plays.

**Width.** The Steps share the width beside the row labels and are never narrower than `grid-step-min-w`. When they don't fit, the Steps and the ruler scroll sideways together, with a scroll bar under them, 6 px high in `edge`, `text-3` under the pointer; the row labels stay, and the ruler stays on top.

**States.** Stopped; playing (the playhead); scrolling (the Steps don't fit); focused (a 2 px `focus` ring around one Step of the selected Pad's row, or of the first row while the selected Pad is in another Bank). The states of one row and its Hits are in [GridRow](GridRow.md).

**Behaviour.** Click an empty Step to add a Hit there, at velocity 100 and one Step long; click a Hit to remove it. Where Hits overlap, the one that starts last is on top. Clicking anywhere in a row selects its Pad. While the Pattern plays, the Grid turns to the page with the playhead when the playhead leaves the Steps in view; after the user scrolls away from it, the Grid stays until the playhead is in view again. Positions are the stored ones: Swing moves Hits only when they play.

**Keyboard.** Tab stops at the Grid once. ← and → move the focused Step, ↑ and ↓ select the Pad above or below, and Space or Return adds or removes the Hit there, as a click does.

**Use.** In the right panel of the Play View (`design/screens/m2/play-view.png`), under Bars, Time Signature and Swing. `G` and the tabs GRID and PAD SETTINGS switch the panel.

**egui.** `Grid::new(&GridState).show(ui)` returns the Pad selected and the edit asked for. Positions and lengths are `GridTick`s; `GridSteps` holds the Pattern's length, bar, beat and Step, and names a position `bar.beat.Step`. One interactive area for all Steps, not one per Step. AccessKit: the area has role `Grid`, named "Grid", with its counts of Pads and Steps as its description (`16 Pads, 32 Steps`) and the focused Step as its value; each row label is a `Button` named "Row A1"; each Hit in view is an `Image` named "Hit A1 1.1.1" with its velocity as its value; the playhead is an `Image` named "Grid playhead" with its position as its value.
