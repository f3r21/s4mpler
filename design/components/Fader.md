# Fader

A horizontal parameter control: label, track with a thumb, and the value in a readout.

**Anatomy.** Capitalised label (72 px column, `fader-label-w`), a 4 px (`fader-track`) `line` track with a fill in the Pad's colour and a 6 × 14 px (`fader-thumb` × `fader-thumb-h`) `text` thumb, then a `Readout` (96 px, `fader-readout-w`). Bipolar parameters (pan, tune, cents) fill from a centre tick (7 px tall, `fader-tick-h`) in `edge` instead of from the left.

**States.** Rest; dragging (looks like rest: the thumb and the readout follow the pointer); focused (2 px `focus` ring around the thumb); at default (the readout value in `text-3`).

**Behaviour.** Drag anywhere on the track. ⇧-drag moves at one tenth of the speed. Scroll steps. Double-click or ⌥-click resets to the default. Double-click the readout to type. Arrow keys step when focused. Ranges and defaults come from the Pad Settings in `m1-chops.md`; cutoff moves on a logarithmic scale. Volume's track runs from −60 dB to +6 dB in dB, and its leftmost position is −∞ dB (silence). A drag is one undoable edit, made when the drag ends; the sound follows the drag from the next buffer.

**Use.** Every continuous Pad Setting and Master FX parameter. Never a knob: rows of faders read and compare faster on a laptop screen.

**egui.** `Fader::new(name, &mut value, range, Unit::Decibels).bipolar().log().integer().silent_at_min().default_value(0.0).step(0.5).color(pad_colour)`; one interaction rect over track and thumb; AccessKit role `Slider` named by the label, with the formatted value as its value text and SetValue, Increment and Decrement actions.
