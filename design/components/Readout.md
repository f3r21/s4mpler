# Readout

A recessed box that shows one value with its unit in B612 Mono; double-click turns it into a text field.

**Anatomy.** `readout` fill, 1 px `line` border, `radius-1`, `value` style, right-aligned inside faders and left-aligned alone. The transport time may use `readout-xl` with the length in `text-4`.

**States.** Showing; editing (border `text`, focus ring, caret, the bare number selected); invalid entry (border `danger` until corrected or cancelled). Next to a `signal` LED while playing.

**Behaviour.** Double-click edits. Return confirms, Esc cancels, the value clamps to its range. Units may be typed or omitted (`3.5k`, `3500 Hz`).

**egui.** `Readout::new(text)` and `Readout::editable(&mut value, parse)`; a `TextEdit` only while editing; AccessKit label is the parameter name.
