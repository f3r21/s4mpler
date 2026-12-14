# Pad

One of the 16 playable positions of a Bank, showing its name, key, colour and Chop.

**Anatomy.** `raised` box, 1 px `line` border, `radius-1`. Top row: Pad name (A1–D16) in its Pad colour and its `KeyCap`. A 3 px bar (`pad-bar-h`) in the Pad colour when it holds a Chop. Bottom: the Chop length and active modes in `value` style; on one line that ends in `…` when it is too long, in the compact size. The Play View size (118 px tall, `pad-h-large`) adds the Chop's waveform in the Pad colour: a 40 px Display well (`pad-waveform-h`) under the top row, in place of the bar, with the Chop length under it and the modes after the length in `value` 10 px `text-3`, separated by ` · `. Every active mode shows in full: one that does not fit starts the next line, and the well gets lower when they need more than two; an empty large Pad keeps the bar just above "Empty". The bar and the waveform use the bright tone on the selected Pad and the `-dim` tone otherwise (M1-AC-28); the name keeps the bright tone, since the `-dim` tones are below 4.5:1 for text.

**States.** Empty (name `text-4`, bar `line`, "Empty"); filled; selected (2 px `text` border); focused by the keyboard (2 px `focus` ring, 2 px offset); sounding (`signal` LED at the top right, for as long as any Voice of it sounds); drop target while dragging another Pad (2 px dashed `text-3`, 4 px dashes (`pad-drop-dash`) 3 px apart (`pad-drop-gap`), with what will happen: "Drop: move" or "Drop: swap"); Source missing (name, bar and text in `danger`).

**Behaviour.** Click selects and plays. The Pad's key plays it; ⇧ + key stops it. Drag onto another Pad moves the Chop there, or swaps the two Pads if the target has a Chop (M1-AC-31).

**Use.** 4 × 4 grid in Pad order, Pad 1 top left, keys `1 2 3 4 / Q W E R / A S D F / Z X C V`. Compact (56 px, `pad-h`) in the Chop View, large (118 px, `pad-h-large`) in the Play View.

**egui.** `Pad::new(&pad_state).size(PadSize::Compact)`; drag-and-drop with egui's DnD; AccessKit role `Button` named "Pad A4, key 4, Chop 3.17 s", with ", Drop: move" or ", Drop: swap" added while it is a drop target.
