# SongEntryBlock

One Song Entry of the Song strip: its place in the Song, its Pattern and how many times that repeats.

**Anatomy.** `raised` box, 1 px `line` border, `radius-1`, `song-entry-w` wide. From the left: a square LED (`led`); the entry's place in the Song in `value` 10 px `text-3`, at least two digits; the Pattern's name in `body` with its number in the Pattern list under it in `value` 10 px `text-3`, e.g. `P02`; at the right the repeats in `value`, e.g. `×2`. A name too long for the block ends in `…`.

**States.** Rest; hover (border `text-3`); pressed (fill `line`); selected (1 px `text` border); playing (LED `signal`); focused (2 px `focus` ring, 2 px offset). Selected and playing are independent.

**Behaviour.** Click, or Space or Return while focused, selects the entry.

**Use.** In the Song strip at the bottom of the Play View (`design/screens/m2/play-view.png`), at most 256 side by side in the order they play, `space-1` apart; the row scrolls sideways when it is wider than its room. Above it `SONG` and the count (`6 / 256`); the Buttons PLAY SONG, PLAY FROM ENTRY (with the selected entry's place) and ADD (with the current Pattern's number, `ADD P01`); and what acts on the selected entry: the arrows that move it, the repeats with − and +, and REMOVE (danger).

**egui.** `SongEntryBlock::new(id, &state)`; AccessKit role `ListBoxOption`, selected for the selected one, named "Song Entry 02, Chorus, P02, ×2", with ", playing" added.
