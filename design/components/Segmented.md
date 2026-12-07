# Segmented

A set of latching buttons of which exactly one is on: view tabs, Trigger Mode, Voice Mode, filter type, Bank, Choke Group.

**Anatomy.** Separate `Button`s 4 px apart, or, for the view tabs only, a joined strip inside one `edge` border with no gaps. The option that is on is latched (`text` fill, `ground` label).

**States.** As `Button`. Exactly one option is on; clicking the one that is on does nothing.

**Behaviour.** Arrow keys move the choice when the group has focus. Bank also answers ← and → anywhere in the app; the view tabs answer Tab.

**Use.** Two to nine options. Short labels in capitals; numbers centred in square buttons (`control-h` wide).

**egui.** One widget, `Segmented::new(&mut value, options)`, painting `Button` metrics from tokens; AccessKit role `RadioGroup` with each option a `RadioButton`.
