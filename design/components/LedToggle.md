# LedToggle

An on/off switch drawn as a button with a square LED: the LED is `signal` when on and `line` when off.

**Anatomy.** `Button` at rest (never latched fill), a 6 px `led` square, then the label.

**States.** Off (LED `line`), on (LED `signal`), plus the `Button` states. Disabled for settings that arrive in a later milestone (Sync to BPM until M5).

**Behaviour.** Click toggles. `aria-pressed` reflects the state.

**Use.** Independent on/off Pad Settings (Loop, Reverse) and the Metronome. Choices between named modes use `Segmented` instead.

**egui.** `LedToggle::new(&mut bool, label).enabled(bool)`; AccessKit role `Button` with its toggled state (AccessKit 0.25 has no `ToggleButton` role).
