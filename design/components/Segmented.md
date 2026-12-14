# Segmented

A set of latching buttons of which exactly one is on: view tabs, Trigger Mode, Voice Mode, filter type, Bank, Choke Group, Quantize.

**Anatomy.** Separate `Button`s 4 px apart, or, for the view tabs only, a joined strip inside one `edge` border with no gaps. The option that is on is latched (`text` fill, `ground` label). A Bank with Hits in the current Pattern carries a [Bank marker](BankMarker.md).

**States.** As `Button`. Exactly one option is on; clicking the one that is on does nothing.

**Behaviour.** Tab stops at the group once, on the option that is on. ← and → then move the choice, and the focus ring with it. Bank also answers ← and → while no control has focus; the view tabs answer ⌘1 (Play View) and ⌘2 (Chop View), shown as key caps beside them in the order of the tabs.

**Use.** Two to nine options. Short labels in capitals; numbers centred in square buttons (`control-h` wide).

**egui.** One widget, `Segmented::new(&mut value, options)`, painting `Button` metrics from tokens; AccessKit role `RadioGroup` with each option a `RadioButton`.
