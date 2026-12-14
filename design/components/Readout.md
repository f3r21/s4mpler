# Readout

A recessed box that shows one value with its unit in B612 Mono; double-click turns it into a text field.

**Anatomy.** `readout` fill, 1 px `line` border, `radius-1`, `value` style, right-aligned inside faders and left-aligned alone. The transport time may use `readout-xl` with the length in `text-4`.

**States.** Showing; at default (an adjustable one: the value in `text-3`); live (what it shows is happening now, as the transport's Position while a Pattern plays: the value in `signal`); focused (2 px `focus` ring); editing (border `text`, focus ring, caret, the bare number selected); invalid entry (border `danger` until corrected or cancelled). Next to a `signal` LED while playing.

**Behaviour.** Double-click edits; so does Space or Return while it has focus. Return confirms; so does Tab or ⇧Tab, which then moves the focus; Esc or a click elsewhere cancels; the value clamps to its range. Text that is not a value is not confirmed and keeps the focus. Units may be typed or omitted (`3.5k`, `3500 Hz`); a time without a unit is in ms, a frequency without one in Hz. A Readout that only shows a value takes no focus. The text offered for editing keeps the unit where the shown unit changes with the value (`180 ms`, `3.5k`).

**Adjustable.** A Readout without a Fader beside it (Project Tempo, Metronome volume) also takes the gestures of a Fader. Dragging up raises the value and down lowers it, one step every 4 px (`readout-drag-step`); ⇧ makes the drag one tenth as fast. Scrolling steps it, a notch at a time (a trackpad's moves add up to notches), and so do the arrow keys while it has focus; ⇧ makes a step one tenth. ⌥-click resets it to its default; double-click types, as in every Readout. The value stays on whole tenths of a step, typed ones too. A level goes to −∞ dB (silence) below −60 dB, as on a Fader. A drag is one undoable edit, made when the drag ends; the sound follows the drag from the next buffer.

**Width.** It fills the width it is given; `.fit()` makes it as wide as its text and suffix plus `space-2` on each side, for a toolbar (the transport time, the Zoom length).

**egui.** `Readout::new(name, text)` and `Readout::editable(name, &mut value, unit, range)`; a `TextEdit` only while editing; AccessKit role `TextInput` (egui drops the name of a `Label`), named by the parameter, with the formatted value as its value and a SetValue action that takes typed text. `.adjustable(default, step)` adds the Fader's gestures, with Increment and Decrement actions, and `.silent_below(-60.0)` the step to silence; `.live(bool)` shows the value as happening now.
