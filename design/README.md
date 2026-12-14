# s4mpler design system

The look and feel of s4mpler, direction **A · Instrument**, approved by the maintainer on 2026-12-07 (ADR-0012). This folder is the copy agents work from; it is complete on its own.

| File | What |
|---|---|
| `tokens.json` | Every colour, type style, spacing, radius and size. The only place a value is defined. |
| `components/<Name>.md` | Guidelines per component: anatomy, states, behaviour, how to build it in egui. |
| `fonts/` | B612 and B612 Mono, with Noto Sans Symbols 2 as the fallback for symbols they lack (⌘), SIL OFL 1.1, shipped unmodified inside the app. |
| `kits/<id>/kit.json` | A Kit (ADR-0013). `instrument` is the default and the only one until M7; the format is in `docs/specs/m7-kits.md`. |
| `screens/<milestone>/` | Images of each milestone's approved screens, with a README. The layout reference for UI tickets. |

The maintainer also keeps two private design files on claude.ai: the design system with live previews (https://claude.ai/artifact/4TpyBNes4sAuKgbrSL6h3N) and the mockup canvas with the M1 and M2 screens and the three directions that were compared (https://claude.ai/artifact/KpQNkZ6HCjrFNmb5NjipSG). When they change, the maintainer exports `tokens.json`, the component guidelines and the approved screens here; agents never need the links.

## Rules for agents building UI

1. Read every value through `s4mpler-ui`: colours and part settings from the active Kit, sizes and type from `tokens.json`. A literal colour, size or font name in a view is a bug.
2. Build each component once, in `s4mpler-ui`, as its `components/<Name>.md` describes; views compose components.
3. Every component gets stories in `s4mpler-gallery`, one per state listed in its guideline, and each story is an image snapshot (ADR-0010 seam 5). New or changed snapshots need the `snapshots-approved` label (ADR-0011).
4. A component the guidelines don't cover yet: build it from the principles below, add its guideline here, and say so in the PR.
5. Follow the interaction conventions and content rules below exactly; they are acceptance criteria for every control.

## Principles

1. **The audio is the content.** Waveforms sit in recessed `readout` wells; everything around them stays dark and quiet (`ground`, `panel`, `raised`).
2. **One live colour.** `signal` amber means *happening now*: the playhead, a sounding Pad's LED, the transport while it plays, an LED that is on. It is never decoration and never a brand accent.
3. **Pad colours are identity.** Each of the 16 Pad positions owns one colour (`pad-01` … `pad-16`) in every Bank. It appears only on that Pad, its Chop, its Overview marker and its Hits in the Grid. Selected uses the bright tone, everything else the `-dim` tone; a Hit uses both, the bright one up to its velocity.
4. **Hard edges, no effects, by default.** In the Instrument Kit every corner is `radius-1` (2 px), with no shadows, gradients, textures or glow. Lines are 1 px (`stroke`); selection and Chop boundaries are 2 px (`stroke-strong`). Other Kits may add materials, textures and glow within the rules under *Kits*.
5. **Numbers are instruments.** Every value is set in B612 Mono (`value`, `value-lg`, `readout-xl`) inside a readout, with its unit.
6. **Labels, not sentences.** Working panels carry capitalised labels (`label`) and values. Explanations live in tooltips, empty states and error messages, never as paragraphs inside a panel.

## Kits

s4mpler's look can be changed the way a physical instrument can be dressed: with a **Kit** made of five interchangeable **Kit Parts** (ADR-0013). Each part can be taken from any installed Kit, like swapping keycaps between keyboards.

| Part | What it dresses | What it can change |
|---|---|---|
| **Shell** | Window background and panels | Colours; a Texture (bundled, generated, or the user's image) |
| **Caps** | Every button and segment | Profile (flat, domed, sculpted), material (matte rubber, gloss plastic, metal, translucent), colourway with accent caps (Play, Tap Chop, Overdub, Record), travel when pressed |
| **Pad Set** | The Pads | Material (opaque rubber, translucent lit in the Pad colour), a Texture, a different cap on chosen Pads |
| **Lights** | LEDs, sounding Pads, playhead | Colour, shape (square, round, bar), glow, pulse, decay; the playhead has its own colour |
| **Display** | Chop Strip, Overview, Zoom, readouts | Style (Instrument, LCD amber, OLED white, phosphor green); waveforms always keep their Pad colours |

The Pad palette belongs to the Kit; a Project may recolour single Pads. The app bundles four Kits, whose colours are the four themes of this system: **Instrument** (default), **High contrast**, **Warm** and **Cool**, plus extra parts.

Rules every Kit keeps, checked when a Kit is saved or imported (the app warns and offers a one-click fix):

- No Texture behind a Display, a waveform or a value.
- Text reaches 4.5:1 on every surface it sits on, textured ones included (measured against the texture's lightest and darkest areas); 7:1 in High contrast. Control edges, waveforms, lights and the playhead reach 3:1.
- Parts never change a control's size or place: every Kit uses the approved layout.
- Motion is limited to a cap sinking when pressed, a Pad's light decaying after it stops, and an optional slow pulse on lit lights; all three stop when macOS Reduce Motion is on.

## Content

- English only. Glossary terms keep their capitals: Source, Chop, Pad, Bank, Pad Settings, Chop View, Play View, Pattern, Song.
- Section and control labels: capitals, short (`VOLUME`, `PAD A4 · SETTINGS`, `SNAP`). Names, messages, tooltips: sentence case.
- Units: `dB`, `st` (semitones), `ct` (cents), `ms` under 1 s then `s`, `Hz` under 1 kHz then `kHz`, `%`, `BPM` (always one decimal), pan `L40` / `C` / `R25`. Negative numbers use the minus sign `−` (U+2212). Times read `m:ss.mmm`.
- Errors name the thing and the reason: *"Street ambience.wav can't be imported: it has 6 channels; s4mpler takes mono or stereo."* No apologies, no exclamation marks.
- Status bar: the result or the refusal of a command takes the place of the keys for 6 seconds, or until it is undone: *"Pattern 02 deleted with its 2 Song Entries. ⌘Z restores it."*
- Tooltips: name, then range or effect, then the shortcut: *"Snap to zero crossing · moves edges to the nearest zero crossing within 5 ms"*.

## Visual foundations

**Colour.** Four themes in `tokens.json`, one per bundled Kit (Instrument, High contrast, Warm, Cool). Surfaces step up by a few percent: `readout` (recessed) < `ground` < `panel` < `raised`. Text uses four steps: `text` for values and primary text, `text-2` for control labels, `text-3` for units and meta, `text-4` for capitalised section labels and hints. `edge` outlines every control (3.4:1 or better); `line` is for dividers and tracks only. `danger` marks destructive actions and missing files.

**Type.** B612 was drawn with Airbus for cockpit screens: open shapes, distinct `1 l I 0 O`, legible at small sizes on dark grounds. B612 Mono carries every number. Sizes stay small (10–13 px) and the hierarchy comes from capitals, tracking and weight, not size. One `readout-xl` per view at most.

**Space.** 4 px grid: `space-1` inside readouts, `space-2` between controls, `space-3` between rows, `space-4` panel padding, `space-6` between regions.

**Shape.** `radius-1` everywhere. LEDs are 6 px squares (`led`), never circles. Fader thumbs are 6 × 14 px bars (`fader-thumb` × `fader-thumb-h`).

**States.** Rest: `raised` fill, `edge` border. Hover: border `text-3`. Pressed: fill `line`. Latched (on): fill `text`, label `ground`. Disabled: label `edge`, no border change, no hover. Focus: 2 px `focus` ring, 2 px offset. Selected Pad or Chop: 1–2 px border in its Pad colour (Chop) or `text` (Pad).

**Motion.** Only what reports time: the playhead and meters move. Nothing animates layout, opens with easing or pulses.

## Pad palette

Hue = 70° + 22.5° × ((5 × (pad − 1)) mod 16) in OKLCH, so Pads side by side are 112.5° apart and Pads stacked are 90° apart. Bright tones alternate between two lightness tiers in a checkerboard (L 0.74 / 0.66, chroma 0.105), and every Pad also shows its name and key, so colour is never the only cue. Dim tones are L 0.57 / 0.53, chroma 0.075, all at 3.6:1 or more on `readout`.

## Interaction conventions

These follow what producers already know from other audio software:

| Gesture | Effect |
|---|---|
| Drag a fader, or an adjustable readout up or down | Change the value |
| ⇧-drag | Fine adjustment, one tenth of the speed |
| Scroll over a control | Step the value |
| Double-click or ⌥-click a control | Reset to its default |
| Double-click a readout | Type a value; Return confirms, Tab confirms and moves on, Esc cancels |
| Tab, ⇧Tab | Move keyboard focus to the next or previous control, left to right in a row; Esc takes it away |
| Space or Return on a focused control | Press it; on a readout, type a value |
| Arrow keys on a focused control | Step; ⇧ for fine |
| Drag a Pad onto another Pad | Move the Chop, or swap the two Pads |

## Iconography

There is no logo yet: the wordmark is `S4MPLER` set in `label-strong`. There is no icon font. Text labels are preferred. The few glyphs (play, stop, record, settings) are drawn from simple geometry: filled triangles and squares, or a 1.5 px stroke at 14 px, in `text-2`, `text` when active, `signal` while playing.

## Accessibility

- Text is 4.5:1 or better on its ground; `text-4` is the faintest text (4.7:1 on `raised`).
- Control borders (`edge`), the focus ring and waveforms outside Chops reach 3:1.
- Every control has an accessible name in egui (AccessKit), which the app tests use too.
- Pads never rely on colour: each shows its name (A1) and key (1).
