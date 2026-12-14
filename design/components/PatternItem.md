# PatternItem

One row of the Pattern list: the Pattern's number, its name, its Bars and its Time Signature.

**Anatomy.** `raised` box, 1 px `line` border, `radius-1`, as wide as the list. From the left: a square LED (`led`); the Pattern's number in the list in `value` `text-3`, always two digits; the name in `body` with the details under it in `value` 10 px `text-3`, e.g. `2 BARS · 4/4`. A queued Pattern has the tag `NEXT` at the right: `label` in `text-2`, 1 px `text-3` border, `radius-1`. A name or details too long for the row end in `…`.

**States.** Rest; hover (border `text-3`); pressed (fill `line`); current (1 px `text` border); playing (LED `signal`); queued (the `NEXT` tag); renaming (the name is a text field: `readout` fill, `text` border, caret, the whole name selected); invalid name (the field's border `danger`); focused (2 px `focus` ring, 2 px offset). Current, playing and queued are independent: while a Pattern plays, the current one is also the playing one, unless the playing one was just deleted. While the Song plays, the playing one is the Pattern of the Song Entry that sounds, often not the current one; none is queued.

**Behaviour.** Click, or Space or Return while focused, chooses the Pattern. Renaming begins from the list's RENAME button and follows a Readout's typing: Return or Tab confirms, Esc or a click elsewhere cancels. A name is trimmed; an empty one is not confirmed and keeps the focus.

**Use.** A list of at most 99 in Pattern order, `space-1` apart, `pattern-list-w` wide, which scrolls when it is taller than its room. Above it `PATTERNS` and the count (`4 / 99`); under it the Buttons NEW, DUPLICATE, RENAME and DELETE (danger), which act on the current Pattern.

**egui.** `PatternItem::new(id, &state).show(ui)` returns the response and a confirmed name; `PatternItem::begin_rename(ctx, id, name, from_key)` begins renaming. AccessKit role `ListItem`, selected for the current one, named "Pattern 01, Verse, 2 BARS · 4/4", with ", playing" or ", next" added; the text field is a `TextInput` named "Pattern name".
