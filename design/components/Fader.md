# Fader

A horizontal parameter control: label, track with a thumb, and the value in a readout.

**Anatomy.** Capitalised label (72 px column), a 4 px `line` track with a fill in the Pad's colour and a 6 × 14 px `text` thumb, then a `Readout` (96 px). Bipolar parameters (pan, tune, cents) fill from a centre tick in `edge` instead of from the left.

**States.** Rest; dragging; focused (2 px `focus` ring around the thumb); at default (the readout value in `text-3`).

**Behaviour.** Drag anywhere on the track. ⇧-drag moves at one tenth of the speed. Scroll steps. Double-click or ⌥-click resets to the default. Double-click the readout to type. Arrow keys step when focused. Ranges and defaults come from the Pad Settings in `m1-chops.md`; cutoff moves on a logarithmic scale.

**Use.** Every continuous Pad Setting and Master FX parameter. Never a knob: rows of faders read and compare faster on a laptop screen.

**egui.** `Fader::new(&mut value, range).bipolar().log().unit(Unit::Db).default(0.0)`; one interaction rect over track and thumb; AccessKit role `Slider` with the formatted value as its value text.
