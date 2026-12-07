# s4mpler

A sampler and beat-making app: **Sources** are cut into **Chops**, played on **Pads**, sequenced into **Patterns** and a **Song**, and exported.

## Language

### Sound material

**Source**:
An audio recording held in a **Project**, either imported from a file or made by a **Recording**.
_Avoid_: sample, track, file, clip

**Chop**:
A region of one **Source**, defined by a start and an end position, assigned to exactly one **Pad**.
_Avoid_: slice, cut, sample, region

**Tap Chopping**:
Creating **Chops** by pressing the tap key while a **Source** plays; each press marks a boundary between two **Chops**.
_Avoid_: live slicing, tapping

**Recording**:
Capturing audio into a new **Source**, from an input device (**Input Recording**), from what the Mac is playing (**System Recording**), or from the app's own output (**Resample**).
_Avoid_: capture, take

**Resample**:
A **Recording** of the app's master output, after **Master FX**.
_Avoid_: bounce, re-record

**Source Tempo**:
The tempo in BPM detected for, or set by the user on, a **Source**.
_Avoid_: original BPM, sample BPM

**Source Key**:
The musical key (one of 24 major or minor keys) detected for a **Source**.
_Avoid_: scale, tonality

### Playing

**Pad**:
One of 16 playable positions in a **Bank**, played from a computer key or a click, holding at most one **Chop** and its **Pad Settings**.
_Avoid_: key, slot, button, cell

**Bank**:
A group of 16 **Pads**; every **Project** has four, named A to D.
_Avoid_: page, layer, group

**Pad Settings**:
The sound controls of one **Pad**: volume, pan, tune, envelope, filter, reverse, loop, **Trigger Mode**, **Voice Mode**, **Choke Group** and **Sync to BPM**.
_Avoid_: parameters, properties, pad params

**Trigger Mode**:
Whether a **Pad** plays its whole **Chop** once pressed (**One-shot**) or only while held (**Gate**).
_Avoid_: play mode, hold mode

**Voice Mode**:
Whether pressing a sounding **Pad** restarts it (**Mono**) or layers a new **Voice** over the sounding one (**Poly**).
_Avoid_: retrigger mode, polyphony mode

**Choke Group**:
A numbered set of **Pads** in which starting one **Pad** stops the others that are sounding.
_Avoid_: mute group, cut group, exclusive group

**Voice**:
One sounding instance of a **Chop**, started by a **Pad** press or a **Hit**.
_Avoid_: note, instance

**Sync to BPM**:
A **Pad Setting** that time-stretches the **Chop** so its length follows the **Project Tempo** while its pitch is set only by tune.
_Avoid_: warp, stretch mode, time-stretch mode

**Master FX**:
The fixed chain of effects applied to the whole mix: filter, bitcrusher, compressor, delay and reverb.
_Avoid_: bus effects, global effects, FX chain

### Sequencing

**Pattern**:
A loop of 1 to 4 bars with its own **Time Signature**, holding **Hits**.
_Avoid_: sequence, clip, loop, beat

**Hit**:
One triggering of a **Pad** inside a **Pattern**, with a position, a velocity and a length that only **Gate** pads use.
_Avoid_: note, event, trigger, step (when meaning a hit)

**Step**:
One cell of the **Grid** at the current **Quantize** resolution.
_Avoid_: slot, column

**Grid**:
The editing view of a **Pattern**, with one row per **Pad** and one column per **Step**.
_Avoid_: piano roll, step sequencer, matrix

**Quantize**:
Moving recorded **Hits** to the nearest **Step** of the chosen resolution.
_Avoid_: snap (for timing), align

**Swing**:
Delaying every second **Step** by a percentage, for a shuffled feel.
_Avoid_: shuffle, groove

**Time Signature**:
The meter of a **Pattern**: 3/4, 4/4, 5/4, 6/8 or 7/8.
_Avoid_: meter, measure type

**Overdub**:
Recording new **Hits** into a looping **Pattern** while keeping the **Hits** already there.
_Avoid_: layer recording, record mode

**Count-in**:
One bar of **Metronome** before **Overdub** recording starts.
_Avoid_: pre-roll, lead-in

**Metronome**:
The click that marks beats during playback and **Overdub**, accented on the first beat of each bar.
_Avoid_: click track

**Song**:
An ordered list of **Song Entries** that plays **Patterns** back to back.
_Avoid_: arrangement, chain, playlist, timeline

**Song Entry**:
One **Pattern** plus the number of times it repeats in the **Song**.
_Avoid_: slot, block, section

**Project Tempo**:
The tempo in BPM that playback, the **Metronome** and **Sync to BPM** follow.
_Avoid_: global BPM, master tempo, BPM

### Files

**Project**:
A self-contained folder holding every **Source**, **Chop**, **Pad**, **Pattern**, the **Song** and the **Master FX** settings.
_Avoid_: session, set, document

**Export**:
Writing a **Project**'s audio or MIDI out of the app, as a **Mixdown**, **Stems**, **Chop Files** or a MIDI file.
_Avoid_: bounce, render, save as

**Mixdown**:
One audio file of a **Pattern** or the **Song**, with **Master FX**.
_Avoid_: bounce, render, master

**Stems**:
One audio file per used **Pad** of a **Pattern** or the **Song**, without **Master FX**. Unrelated to separating a song into vocals, drums and bass, which s4mpler does not do in v1.
_Avoid_: tracks, multitrack, parts

**Chop Files**:
One audio file per **Chop** with the **Chop**'s raw audio, plus an SFZ file that maps them to MIDI notes with their **Pad Settings**.
_Avoid_: sample export, slices

### Views

**Chop View**:
The screen for editing **Chops**, made of the **Chop Strip**, the **Overview** and the **Zoom**.
_Avoid_: editor, slicer, waveform view

**Chop Strip**:
The row of small waveforms of the shown **Source**'s **Chops**, each in its **Pad**'s color.
_Avoid_: thumbnails, chop list

**Overview**:
The waveform of the whole shown **Source**, with colored markers where each of its **Chops** comes from.
_Avoid_: minimap, navigator, full view

**Zoom**:
A magnified part of the shown **Source**, with the selected **Chop** highlighted, where **Chop** boundaries are edited.
_Avoid_: detail view, editor

**Play View**:
The screen with the **Pads**, the **Grid**, the transport and the **Song**.
_Avoid_: sequencer view, performance view, main view

### Look

**Kit**:
The whole look of the app: five **Kit Parts** and a Pad palette, stored in one file; exactly one Kit is active.
_Avoid_: theme, skin, style

**Kit Part**:
One of the five swappable parts of a **Kit**: **Shell**, **Caps**, **Pad Set**, **Lights** or **Display**.
_Avoid_: component, module, layer

**Shell**:
The **Kit Part** that dresses the window background and panels, with an optional **Texture**.
_Avoid_: wrap, background, chrome

**Caps**:
The **Kit Part** that dresses every button: profile, material, colourway and travel.
_Avoid_: keycaps, button style

**Pad Set**:
The **Kit Part** that dresses the **Pads**: material, optional **Texture**, and different caps on chosen **Pads**.
_Avoid_: pad skin, pad style

**Lights**:
The **Kit Part** for LEDs, sounding **Pads** and the playhead: colour, shape, glow, pulse and decay.
_Avoid_: LEDs (for the part), highlights

**Display**:
The **Kit Part** for the recessed screens: **Chop Strip**, **Overview**, **Zoom** and value readouts.
_Avoid_: screen, LCD, panel

**Texture**:
An image or generated pattern laid over a **Shell**, **Caps** or a **Pad Set**; never over a **Display**.
_Avoid_: wrap, skin, wallpaper

**Pad Color**:
A **Project**'s own colour for one **Pad**, replacing the **Kit**'s palette colour for that **Pad**.
_Avoid_: pad tint, custom color
