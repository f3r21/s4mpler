# KeyLegend

A row of keys with what each does: the shortcut bar at the bottom of the window.

**Anatomy.** Per key a [KeyCap](KeyCap.md), `space-2`, then the action in `label` style, `text-4`, capitals (`TAP`, `MAKE CHOP`). `space-4` between keys. One row, no wrapping, vertically centred on the KeyCap.

**States.** One: it is not interactive. The keys listed change with the view (the Chop View lists Space, T, Return, the Pad keys, ⇧ + key, the Bank arrows and undo; the Play View the Pad keys, ⇧ + key, the Bank arrows and undo).

**Use.** On the left of the shortcut bar (`design/screens/m1/chop-view.png`), whose right side holds the output status (device, rate, buffer) in `value-sm`, `text-3`. The list comes from the same tables the window matches keys with, so it can't name a key that does something else. B612 Mono has no ⌘ glyph: a shortcut with ⌘ is spelled `Cmd+Z`.

**egui.** `KeyLegend::new(&[("T", "TAP"), …])`; each key is one AccessKit `Label` named `"<cap> <action>"` (`T TAP`).
