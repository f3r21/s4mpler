# Readout

A recessed box that shows one value with its unit in B612 Mono; double-click turns it into a text field.

**Anatomy.** `readout` fill, 1 px `line` border, `radius-1`, `value` style, right-aligned inside faders and left-aligned alone. The transport time may use `readout-xl` with the length in `text-4`.

**States.** Showing; focused (2 px `focus` ring); editing (border `text`, focus ring, caret, the bare number selected); invalid entry (border `danger` until corrected or cancelled). Next to a `signal` LED while playing.

**Behaviour.** Double-click edits; so does Space or Return while it has focus. Return confirms; so does Tab or ⇧Tab, which then moves the focus; Esc or a click elsewhere cancels; the value clamps to its range. Text that is not a value is not confirmed and keeps the focus. Units may be typed or omitted (`3.5k`, `3500 Hz`); a time without a unit is in ms, a frequency without one in Hz. A Readout that only shows a value takes no focus. The text offered for editing keeps the unit where the shown unit changes with the value (`180 ms`, `3.5k`).

**Width.** It fills the width it is given; `.fit()` makes it as wide as its text and suffix plus `space-2` on each side, for a toolbar (the transport time, the Zoom length).

**egui.** `Readout::new(name, text)` and `Readout::editable(name, &mut value, unit, range)`; a `TextEdit` only while editing; AccessKit role `TextInput` (egui drops the name of a `Label`), named by the parameter, with the formatted value as its value and a SetValue action that takes typed text.
