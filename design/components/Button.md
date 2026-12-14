# Button

A rectangular, capitalised command button; it latches when it stands for a state that is on.

**Anatomy.** `raised` fill, 1 px `edge` border, `radius-1`, height `control-h`, label in `label` style (`text-2`), optional key cap at the right, optional 10–14 px glyph (`button-glyph`, 10 px) at the left: play, stop, minus, plus, or an arrow left or right.

**States.** Rest; hover (border `text-3`); pressed (fill `line`); latched (fill `text`, label `ground`, `aria-pressed`); danger (label `danger`, for Delete Chop and other destructive commands); disabled (label `edge`, no hover); focus (2 px `focus` ring, 2 px offset).

**Behaviour.** Click acts on release. A button whose command has a shortcut shows it as a key cap or in its tooltip, never both. Latching buttons (Snap) toggle; commands (Tap Chop) do not.

**Use.** Labels are verbs or the name of the state: `TAP CHOP`, `SNAP`, `DELETE CHOP`. Icon-only buttons need an accessible name with the shortcut.

**egui.** Paint with `ui.painter()` from tokens; expose `Button::new(label).latched(bool).danger().shortcut(Key)`; a button whose label changes (Play/Stop) takes `.min_width(token)`, so what is beside it stays in place; the accessible name is the label plus the shortcut.
