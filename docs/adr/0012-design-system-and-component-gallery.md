# Design system with tokens, a component gallery and per-component snapshots

Accepted 2026-12-07. The maintainer chose visual direction A · Instrument and approved every part below.

The look of s4mpler lives in `design/`: one design-token file, `design/tokens.json` (colour, type, spacing, radius, sizes, the 16-colour Pad palette), a guideline per component in `design/components/`, and the B612 and B612 Mono typefaces in `design/fonts/`. The maintainer edits the design system on claude.ai and exports it to that folder; the folder is complete on its own, so agents never need the design files. The `s4mpler-ui` crate turns `tokens.json` into an `egui::Style` and widget metrics and holds every custom-painted widget (Pad, Fader, Readout, Segmented, LedToggle, KeyCap, Chop Strip, Overview, Zoom, Source list). A `s4mpler-gallery` binary is the project's Storybook: it shows every widget in each state its guideline lists ("stories") with editable inputs, runs natively and in the browser, and is published to GitHub Pages so the maintainer can review components without building the app. Every story is also an `egui_kittest` image snapshot: the fifth test seam of ADR-0010, under the same `snapshots-approved` gate as ADR-0011. Typefaces are bundled in the app, so ADR-0008 allows SIL OFL 1.1 for font files only, as Rerun's `re_ui` does.

Controls follow the conventions of professional audio software: double-click or ⌥-click resets to the default, ⇧-drag adjusts finely, the scroll wheel steps, and double-clicking a readout lets the user type the value. Instructions live in tooltips and empty states, never as sentences inside working panels.

## Considered Options

- Directions B · Studio (mid-grey DAW, IBM Plex Condensed) and C · Ink (pure black, no panels, Martian Mono): compared side by side on the mockup canvas; the maintainer chose A.
- Storybook proper: JavaScript-only, cannot render egui widgets.
- An off-the-shelf egui component library (egui-elegance, egui-components, egui-material3): brings someone else's look, which is what made the first mockups generic.
- Design tokens only as Rust constants: works, but the mockups would drift from the code.
