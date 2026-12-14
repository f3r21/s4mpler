# Grid

The current Pattern as rows of Pads and columns of Steps, where Hits are added and removed.

**Anatomy.** A ruler over 16 [Grid rows](GridRow.md), one per Pad of the current Bank, `grid-row-gap` apart. The ruler has a tick and a `bar.beat` number in `value` 10 px at every beat: bars show the bar alone (`1`, `2`) in `text-2`, the other beats (`1.2`) in `text-4`; where beats are too narrow for their numbers, only bars have them. One column per Step of the Quantize resolution, 1/16 while Quantize is off, over the Pattern's length; where a bar is not a whole number of Steps (7/8 at 1/4), the Pattern's last Step is cut at its end. `space-2` under the rows is the [velocity lane](VelocityLane.md) of the selected Pad. The playhead is a 2 px `signal` line across every row, only while the Pattern plays.

**Width.** The Steps share the width beside the row labels and are never narrower than `grid-step-min-w`. When they don't fit, the Steps, the ruler and the velocity lane scroll sideways together, with a scroll bar under them, 6 px high in `edge`, `text-3` under the pointer; the row labels stay, and the ruler stays on top.

**States.** Stopped; playing (the playhead); scrolling (the Steps don't fit); focused (a 2 px `focus` ring around one Step of the selected Pad's row, or of the first row while the selected Pad is in another Bank). The states of one row and its Hits are in [GridRow](GridRow.md).

**Behaviour.** Click an empty Step to add a Hit there, at velocity 100 and one Step long; click a Hit to remove it. Where Hits overlap, the one that starts last is on top. Clicking anywhere in a row selects its Pad. While the Pattern plays, the Grid turns to the page with the playhead when the playhead leaves the Steps in view; after the user scrolls away from it, the Grid stays until the playhead is in view again. Positions are the stored ones: Swing moves Hits only when they play.

**Drags.** Dragging a Hit up or down sets its velocity, 1 to 127, one step every `velocity-drag-step`. Dragging the right edge of a Gate Hit (its last `grid-hit-grab`, or the right half of a narrower Hit) sets its length in whole Steps, at least one; at most it ends where the Pattern does, also where that cuts its last Step. ⇧ makes either one tenth as fast, and the length a whole number of ticks, at least one. On any other Pad's Hit the edge drags the velocity like the rest. A drag selects the Hit's Pad, so the velocity lane shows its velocity, and the Grid turns no page during it. The pointer shows ↕ over a Hit and ↔ over an edge that drags. A drag is one undoable edit, made when it ends; undo, redo, or another Project drops it.

**Keyboard.** Tab stops at the Grid once. ← and → move the focused Step, ↑ and ↓ select the Pad above or below, and Space or Return adds or removes the Hit there, as a click does.

**Use.** In the right panel of the Play View (`design/screens/m2/play-view.png`), under Bars, Time Signature and Swing. `G` and the tabs GRID and PAD SETTINGS switch the panel.

**egui.** `Grid::new(&GridState).show(ui)` returns the Pad selected, the edit asked for and, during a drag, the Hit as dragged so far (`HitChange`); the app shows that and makes it an edit when the drag ends. Positions and lengths are `GridTick`s; `GridSteps` holds the Pattern's length, bar, beat and Step, and names a position `bar.beat.Step`. One interactive area for all Steps, not one per Step. AccessKit: the area has role `Grid`, named "Grid", with its counts of Pads and Steps as its description (`16 Pads, 32 Steps`) and the focused Step as its value; each row label is a `Button` named "Row A1"; each Hit in view is an `Image` named "Hit A1 1.1.1" with its velocity as its value; the playhead is an `Image` named "Grid playhead" with its position as its value.
