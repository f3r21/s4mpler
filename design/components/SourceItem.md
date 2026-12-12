# SourceItem

One row in the Project's list of Sources: name, then length, rate, channels and Chop count.

**Anatomy.** Name in `body`, details in `value` 10 px `text-3`: length in whole seconds as `m:ss` (the row has no room for `m:ss.mmm`), rate, channels, Chop count, e.g. `3:18 · 44.1 kHz · stereo · 6 Chops`. The shown Source has a `raised` fill and `edge` border.

**States.** Shown; other (transparent, `line` border on hover); focused (2 px `focus` ring, 2 px offset); missing (name and details in `danger`, with the reason).

**Behaviour.** Click shows that Source in the Chop View. Files dropped on the list or anywhere in the window are imported.

**egui.** `SourceItem::new(&source)`; AccessKit role `ListItem`, selected state for the shown one.
