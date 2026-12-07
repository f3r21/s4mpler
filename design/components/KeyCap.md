# KeyCap

A small outlined label for a computer key or shortcut.

**Anatomy.** B612 Mono 10 px in `text-3`, 1 px `edge` border, `radius-1`, 4 px side padding.

**Use.** On Pads (their key), next to buttons whose shortcut matters while working (Tap Chop: `T`), and in the [KeyLegend](KeyLegend.md). Shortcuts use macOS symbols: ⇧ ⌥ ← →; B612 Mono has no ⌘, so it is spelled `Cmd` (`Cmd+Z`). Keys are matched by physical position, so the cap shows the US QWERTY label.

**egui.** `KeyCap::new("Q")`; decorative, so it is excluded from the accessibility tree when its key is already part of the parent's name.
