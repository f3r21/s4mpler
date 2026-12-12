# Select

A field that shows one choice out of a list too long or too wordy for a `Segmented`, and opens the list when clicked: the output device in Settings.

**Anatomy.** Closed: a `Button` at rest that fills its column, height `control-h`, the chosen option in `body` (`text`) at the left, and a small filled triangle pointing down (`text-2`, 8 px, `select-glyph`) at the right. Open: below the field, `space-1` away and as wide as it, a `panel` list with a 1 px `edge` border and `radius-1`, `space-1` padding, one row per option, `control-h` tall, the option in `body` (`text-2`).

**States.** Field: as `Button` (rest, hover, pressed, disabled, focus); never latched. List rows: rest; hover (fill `raised`); chosen (latched: fill `text`, label `ground`); focused (2 px `focus` ring inside the row, in the label colour `ground` on the chosen one); disabled (label `edge`, for an option that exists but can't be chosen now).

**Behaviour.** Click opens or closes the list. Clicking an option chooses it and closes the list; clicking outside or Esc closes it unchanged. Arrow keys ↑ and ↓ step the choice when the field has focus, without opening the list; Space or Return opens it, Tab moves into its rows, and Space or Return chooses one and gives the focus back to the field.

**Use.** Names, sentence case, as the system or the user wrote them (`MacBook Pro Speakers`). For two to nine short options use `Segmented`.

**egui.** `Select::new(name, &mut value, &choices)` with the same `Choice` list as `Segmented`, painting `Button` metrics from tokens, the list in an `egui::Popup` under the field. AccessKit role `ComboBox` named `name` with the chosen label as its value; each row a `ListBoxOption`.
