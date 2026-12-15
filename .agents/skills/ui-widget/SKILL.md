---
name: ui-widget
description: Build or change an s4mpler UI widget or view the way the design system requires. Use for any work in s4mpler-ui, s4mpler-gallery or the views of s4mpler-app that draws something on screen.
---

# Building UI in s4mpler

The look is decided; your job is to reproduce it exactly. `design/` is the source: `tokens.json` for every value, `components/<Name>.md` for each widget, `README.md` for principles, content rules and interaction conventions.

## Steps

1. Read `design/README.md` and the guideline of every component you touch. If the widget has no guideline, write one in `design/components/` first, built from the principles, and mention it in the PR.
2. Take values only through `s4mpler-ui`: colours and part settings (caps, Pad Set, lights, Display) from the active Kit, sizes and type styles from the tokens. No literal colour, size, radius or font name outside `s4mpler-ui`'s Kit and token loaders. Pad colours come from the Kit's palette (or a Project's Pad Color from M7); `signal` only for what is live. Paint every Kit variant the guideline names, or, before M7, Instrument's variant.
3. Build the widget once in `s4mpler-ui`; views compose widgets. Give every interactive part an accessible name (AccessKit): it is how the app tests find it.
4. Implement the interaction conventions in full: drag, ⇧-drag fine, scroll, double-click or ⌥-click to reset, double-click a readout to type, arrows when focused.
5. Add one story per state the guideline lists to `s4mpler-gallery`, with the inputs exposed. Each story is an `egui_kittest` image snapshot (ADR-0010 seam 5). Never edit an image by hand. Where there is a GPU, `cargo xtask bless` writes them. Where there is none (Claude Code's sandbox, a cloud container), CI renders them once the pull request is open (`land-ticket`): let `ci` fail, run `gh run download <run-id> --name snapshots --dir .scratch/snapshots-<run-id>`, look at every `<crate>/tests/snapshots/<name>.new.png` in there, copy each one that shows what the guideline asks for over `crates/<crate>/tests/snapshots/<name>.png`, and commit them with `Rendered by CI (run <run-id>)` in the message. An image you did not mean to change is a bug: fix the code. The PR needs the maintainer's `snapshots-approved` label; `land-ticket` asks for it with a `needs-decision` issue.
6. Check the content rules on every string you add: capitals for labels, sentence case for messages, units and the minus sign as `design/README.md` lists them, no sentences inside working panels.

## Done when

- Every state in the guideline has a story and a snapshot.
- `rg -n '#[0-9a-fA-F]{6}|Color32::from_rgb' crates/ --glob '!crates/s4mpler-ui/src/tokens*'` finds nothing new.
- `cargo clippy --workspace --all-targets -- -D warnings` passes, and so do the snapshot tests: here, or in CI if this machine has no GPU.
