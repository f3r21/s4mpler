# Velocity lane

The velocity of every Hit of the selected Pad, as bars under the [Grid](Grid.md).

**Anatomy.** `velocity-lane-h` tall, `space-2` under the last row and as wide as the Steps, with which it scrolls: the Display's background, 1 px `line` border, `radius-1`. Beside it, under the row labels: `VELOCITY` in `label`, `text-4`, then the Pad's name in `value` 10 px in its bright Pad colour. One bar per Hit, from the Hit's tick and one Step wide whatever its length, in the bright Pad colour, as high as velocity / 127 of the lane less a line of text. Its velocity stands on it in `value` 10 px, `text`. Where Hits overlap, the one that starts last is on top. A velocity that would cover another, or stand less than `space-1` beside it, is left out; that of the Hit dragged, under the pointer or focused always shows.

**States.** With Hits (the lowest and the highest velocity among them); empty (the well alone); crowded (Steps narrower than three figures: some velocities left out); focused (a 2 px `focus` ring around the full height of one Hit's column).

**Behaviour.** Drag anywhere in a bar's column up or down to set its velocity, as on the Hit in the Grid: one step every `velocity-drag-step`, ⇧ one tenth as fast, one undoable edit when the drag ends. Double-click or ⌥-click a bar to reset it to 100. Scrolling scrolls the Steps, as over the rest of the Grid, and sets no velocity. The lane keeps showing the selected Pad while another Bank is shown.

**Keyboard.** One Tab stop after the Grid, none while the Pad has no Hits. ← and → move to the Hit before or after, ↑ and ↓ change its velocity by 10, with ⇧ by 1. Space and Return keep playing and recording the Pattern.

**Use.** Only inside the Grid.

**egui.** `GridState::lane`, a `VelocityLane` with the Pad and its `LaneHit`s; the Grid shows it and returns its changes with `row: None`. AccessKit: role `Slider`, named "Velocity lane", with the focused Hit and its velocity as its value (`A7 1.2.1, velocity 110`) and Increment and Decrement actions that move it by 1; each bar in view is an `Image` named "Velocity A7 1.2.1" with its velocity as its value.
