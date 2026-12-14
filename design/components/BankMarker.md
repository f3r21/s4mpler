# Bank marker

A small square that says a Bank has Hits in the current Pattern, whether it plays or not.

**Anatomy.** A `bank-marker` (4 px) square, `radius-0`, `space-1` from the top and right edges of the Bank's button. It is `text-2`, and `ground` on the latched button, whose fill is light. It is never `signal`: it reports content, not something live.

**States.** On a button at rest; on the latched button; in the legend (the square, `space-2`, then `HITS IN PATTERN` in `label`, `text-4`).

**Use.** On the Bank buttons of the Play View, with the legend at the right end of their row.

**egui.** `Choice::marked("Hits in Pattern")` on an option of a [Segmented](Segmented.md); the text is added to the option's accessible name ("A, Hits in Pattern"). `BankMarker::new("HITS IN PATTERN")` is the legend.
