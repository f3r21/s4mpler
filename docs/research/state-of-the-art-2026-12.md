# State of the art, December 2026

Background research behind the v1 decisions. Read the section that matches what you are deciding; each claim links its source.

## 1. Product landscape

- Koala Sampler (SP-303/404-style workflow) is free on the Mac App Store and, since October 2026, a macOS VST/AU plugin; it resamples output back into new samples and exports to Ableton. https://apps.apple.com/app/koala-sampler/id1479881366 · https://synthanatomy.com/2026/10/koala-sampler-and-koala-fx-are-now-available-as-vst-plugins.html
- Chop-plus-stems is now table stakes in DAWs and plugins (Serato Sample 2, Ableton Live 12.3+, Logic, FL Studio); several new chop plugins shipped in November 2026. s4mpler's differentiators are open source, keyboard-first SP-style workflow, multi-Source provenance view, and a native standalone app.
- Open-source references: INTERSECT (slicer, GPLv3, study only, never copy: ADR-0008) https://github.com/tucktuckg00se/INTERSECT · Shortcircuit XT (sampler architecture) https://surge-synth-team.org/shortcircuit-xt/

## 2. Stack facts

- cpal 0.18: CoreAudio on macOS needs 14.2+, loopback (system audio) recording needs 14.6+; user-defined hosts are supported (basis of the simulated device). https://docs.rs/crate/cpal/latest
- Symphonia: pure Rust decoding of AAC, ADPCM, AIFF, ALAC, CAF, FLAC, MKV, MP1-3, MP4, OGG, Vorbis, WAV, WebM; MPL-2.0; crate forbids unsafe. https://github.com/pdeljanov/Symphonia
- egui_kittest: UI tests through AccessKit queries and image snapshots, can test a whole `eframe::App`; thresholds in `kittest.toml`. https://docs.rs/egui_kittest
- muda: native app menu bar on macOS, Apache-2.0 OR MIT. https://docs.rs/muda
- cargo-packager builds the `.app` and Info.plist and only signs when given an identity. https://docs.rs/crate/cargo-packager/latest
- RealtimeSanitizer: in rustc nightly as `-Zsanitizer=realtime` (merged November 2025); `rtsan-standalone` works on stable for macOS. https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/sanitizer.html · https://lib.rs/crates/rtsan-standalone
- Signalsmith Stretch is a C++11 library (MIT). Existing Rust crates wrap the C++ (`signalsmith-stretch`, `ssstretch`); pure-Rust ports appeared in late 2026 (e.g. neodsp/audio-stretch, ioma8/signalsmith-stretch-rs) and must be audited before use. https://github.com/signalsmith-audio/signalsmith-stretch · https://github.com/neodsp/audio-stretch · https://github.com/ioma8/signalsmith-stretch-rs
- HTDemucs weights: "not covered by the MIT license, and are provided only for scientific purposes" (maintainer, facebookresearch/demucs issue #327). Basis of ADR-0009.

## 3. Distribution without the paid Apple Developer Program

- Developer ID certificates and notarization require Apple Developer Program membership (99 USD/year). https://developer.apple.com/support/developer-id/
- Apple Silicon only runs signed code; an ad-hoc signature (`codesign -s -`) is enough for code you don't distribute, and the linker adds one automatically. https://developer.apple.com/forums/thread/698167
- macOS Sequoia removed Control-click to bypass Gatekeeper; users approve a blocked app in System Settings > Privacy & Security > Open Anyway. https://developer.apple.com/news/?id=saqachfa
- Homebrew disabled casks that fail Gatekeeper checks in September 2026. https://brew.sh/2025/11/12/homebrew-5.0.0
- Tools such as curl don't set the quarantine attribute, so Gatekeeper doesn't check what they download; malware abuses this, so s4mpler does not rely on it. https://developer.apple.com/forums/thread/666452

## 4. Spec-driven development for coding agents

Tools and formats:

- GitHub Spec Kit (MIT): constitution → specify → clarify → plan → tasks → implement, 30+ agent integrations. https://github.github.com/spec-kit/
- Kiro: `requirements.md` (user stories, EARS acceptance criteria), `design.md`, `tasks.md` with dependency waves run in parallel. https://kiro.dev/docs/specs/
- AGENTS.md was donated to the Linux Foundation's Agentic AI Foundation in December 2025. https://openai.com/index/agentic-ai-foundation/
- Matt Pocock's skills (MIT), used here: grilling → GLOSSARY.md and ADRs → `to-spec` → `to-tickets` (tracer bullets with blocking edges) → `implement-spec` (parallel subagents, `tdd`) → `code-review`. https://github.com/mattpocock/skills

Evidence, and how this repo applies it:

- An ESEM 2026 study of 88,052 open-source PRs found specified and unspecified PRs had nearly identical defect and rework rates once matched for risk; spec presence mostly tracked task difficulty. Specs here exist for direction and auditability; quality comes from tests. https://drops.dagstuhl.de/storage/00lipics/lipics-vol394-esem2026/LIPIcs.ESEM.2026.84/LIPIcs.ESEM.2026.84.pdf
- A CMU/Google study of practice found implementation detail helps agents but makes specs decay, and recommends: keep what-level content in a long-lived spec and implementation detail in change-scoped places; put conventions in shared instruction files; have humans write or approve acceptance criteria; record rationale; don't let one agent write the spec, the code and the review. Applied: `v1-overview.md` is the living what-level spec, milestone issues are change-scoped, AGENTS.md and CONTRIBUTING.md hold conventions, the maintainer approves acceptance criteria, ADRs hold rationale, and `code-review` and verification run in fresh agents. https://arxiv.org/pdf/2608.25202
- Google found agents that first document pre-conditions, post-conditions and undefined behaviour before writing tests detected 9.8 percentage points more bugs. Applied: EARS criteria include IF/THEN error cases. https://research.google/pubs/grounding-ai-agents-in-contracts-an-empirical-evaluation-of-spec-driven-test-generation/
- SpecBench: frontier agents saturate visible test suites while failing held-out tests that combine the same features; the gap grows with code size, and the commonest failure is features that each pass alone but don't compose. Applied: every milestone ends with a verification ticket whose agent writes composite scenarios from the spec without seeing the implementation, and criteria include error-rejection cases. https://arxiv.org/pdf/2605.21384
- SlopCodeBench shows agent-written code degrading over long iterative extensions. Applied: periodic `improve-codebase-architecture` runs and code review per milestone. https://arxiv.org/html/2603.24755

## 5. Porting C/C++ to Rust with agents

- Agentic, test-driven translation beats single-shot LLM queries, but agents still produce translations that diverge from the original, so differential testing against the original is the gate. Most results are on C, not template-heavy C++. https://homes.cs.washington.edu/~mernst/pubs/c-to-rust-ieeesp2026.pdf · https://www.arxiv.org/pdf/2510.03879 · https://arxiv.org/pdf/2405.11514

Method for a DSP port (e.g. Signalsmith Stretch):

1. Build the pinned C++ original as a dev-dependency oracle.
2. Measure the original's own noise floor (output change under −120 dB input perturbation); the port must stay within that order. Bit-exactness is not expected (different FFTs).
3. Sweep stretch ratios 0.25 to 4, pitch ±24 semitones, presets, block sizes 1 to 8192, sample rates, mono and stereo, streaming versus whole-buffer, reset and reuse.
4. Signals: sines, chirps, impulses, pink noise, chords, CC0 drum loops.
5. Metrics: time-domain SNR where phase is deterministic, log-spectral distance, STFT magnitude difference per band, exact output length and latency.
6. Differential fuzzing over random parameters: no NaN, infinity or panic; bounded spectral deviation.
7. Real-time checks on the port's processing (ADR-0005); speed within 1.5× of the C++ on arm64.
8. Remove the C++ from release builds only when every gate passes; keep it as the regression oracle.

## 6. One agent setup for Claude Code and Antigravity

- Claude Code reads `AGENTS.md` natively since v2.1.277 (September 2026) when no `CLAUDE.md` or `CLAUDE.local.md` exists; it does not read `.agents/`, and loads skills only from `.claude/skills/`. https://docs.kanaries.net/topics/AICoding/claude-code-agents-md · https://www.ssw.com.au/rules/symlink-agents-to-claude
- Claude Code project config: `.claude/settings.json` (plugins via `enabledPlugins`), `.mcp.json` for project MCP servers. https://code.claude.com/docs/en/settings
- Antigravity loads `AGENTS.md` and `.agents/rules/*.md` as always-on rules, skills from `.agents/skills/` (legacy `.agent/` still read), workspace MCP servers from `.agents/mcp_config.json`, hooks from `.agents/hooks.json`. Skills, workflows and MCP tools share a 20,000-token budget. https://antigravity.google/docs/rules · https://antigravity.google/docs/skills · https://antigravity.google/docs/mcp
- Antigravity IDE workspace hooks have been reported not to fire (IDE 1.107, Windows); this repo doesn't depend on hooks. https://discuss.ai.google.dev/t/stop-and-posttooluse-hooks-in-agents-hooks-json-never-fire-antigravity-ide-1-107-0-windows/178288

## 7. Keeping agents current on Rust

- Edition 2024 implies `resolver = "3"`, which prefers dependency versions compatible with `package.rust-version`; `cargo add` follows it. https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html
- `cargo info <crate>` shows a crate's versions, features and metadata from the registry. https://man.archlinux.org/man/extra/rust/cargo-info.1.en
- Claude Code has an official `rust-analyzer-lsp` plugin (diagnostics, definitions, references, types). https://claude.com/plugins/rust-analyzer-lsp
- docs.rs MCP servers exist in several flavours; `docsrs-mcp` (Apache-2.0, one maintainer) reads rustdoc JSON from docs.rs and resolves the version from `Cargo.lock`, then falls back to the latest. https://github.com/dmvk/docsrs-mcp
- `rust-analyzer-mcp` (MIT) exposes rust-analyzer to any MCP client: symbols, definitions, references, hover, diagnostics. https://github.com/zeenix/rust-analyzer-mcp
- Microsoft's Pragmatic Rust Guidelines (MIT) publish an agent-oriented single file; its AI section asks for idiomatic APIs, thorough docs, strong types, testable APIs and good coverage. Vendored in `docs/vendor/rust-guidelines/`. https://microsoft.github.io/rust-guidelines/agents/all.txt

## 8. A professional interface and a component workshop for egui

Researched 2026-12-07, after the maintainer judged the first M1 mockups generic ("AI slop").

- **Why the first mockups read as generic.** Design writers in 2026 name the same fingerprints of machine-made UI: Inter as the only typeface, purple-to-blue gradients, the same large corner radius on every card, rows of identical cards, a coloured border down one side of a card. The first mockups had three of them: Inter, rounded bordered cards around everything, and instructional sentences inside the interface. https://www.925studios.co/blog/ai-slop-design-tells · https://noqta.tn/blog/ai-design-slop-overused-ui-patterns-fix-2026 · https://github.com/Laith0003/ux-skill/wiki/Anti-AI-slop-ban-list
- **What professional audio software does.** Ableton Live 12 reworked its interface for less clutter and added themes with cool, neutral or warm tones and high-contrast variants. https://cdm.link/2023/11/ableton-live-12-everything-new/ · https://ableton.com/en/live/all-new-features
- **Control conventions users already know.** Across vendors: double-click (or ⌥-click) resets a control to its default, ⇧-drag adjusts finely, the scroll wheel adjusts, and a value can be typed. https://support.harrisonaudio.com/hc/en-gb/articles/14835643413149-Mouse-Keyboard-Modifiers · https://manual.minimal.audio/current-manual/additional-settings/key-commands · https://www.fabfilter.com/help/pro-l/using/knobs · https://help.apple.com/logicpro/mac/9.1.6/en/logicpro/usermanual/chapter_10_section_5.html
- **Storybook's model.** A story is one state of one component; the same stories drive development, visual tests and documentation. Storybook itself is JavaScript-only. https://storybook.js.org/docs/why-storybook
- **Rust-native equivalents.** For GPUI: Zed replaced its standalone storybook binary with an in-app `component_preview` crate; `gpui-storybook` and `hblank` are third-party Storybook analogues. For egui there is no maintained Storybook; the pattern is egui's own widget gallery in `egui_demo_lib`, which also runs on the web. https://git.secluded.site/zed/commit/1391918bc705c7b67816c86b612d519f7b535529 · https://docs.rs/crate/hblank/0.1.1 · https://www.egui.rs/
- **Snapshot testing.** `egui_kittest` (MIT/Apache-2.0) drives egui through AccessKit, renders with wgpu, compares image snapshots and can record MP4s of a test. https://docs.rs/egui_kittest
- **Design tokens in an egui app.** Rerun's `re_ui` keeps its look in a JSON design-token file loaded into `egui::Style`, with hot reload during development. The crate is licensed `(MIT OR Apache-2.0) AND OFL-1.1` because it bundles fonts: a precedent for shipping OFL fonts in a permissively licensed Rust app. https://docs.rs/crate/re_ui/0.22.1/source/src/design_tokens.rs · https://docs.rs/re_ui/0.29.0/re_ui/trait.HasDesignTokens.html
- **Text rendering.** egui 0.34 switched font rendering to skrifa with hinting and added an API for variable-font axes, so a custom typeface renders crisply. https://newreleases.io/project/github/emilk/egui/release/0.34.0
- **Typefaces.** Almost every distinctive free typeface is SIL OFL 1.1 (B612, IBM Plex, Martian Mono, JetBrains Mono, Inter), which ADR-0008 does not list. Bundling one needs ADR-0008 to allow OFL-1.1 for font files; ADR-0012 proposes that.

## 9. Kits: dressing the app like a physical instrument

Researched 2026-12-07 for ADR-0013 and the M7 spec.

- **Keycap vocabulary.** A keycap profile is its shape, height and contour; common ones are OEM, Cherry, XDA, DSA and SA. "Sculpted" profiles change height and tilt by row, "uniform" ones keep every key the same; tops are spherical, cylindrical or flat. The Caps part borrows this: `flat`, `domed`, `sculpted`. https://www.daskeyboard.com/blog/types-of-keycap-profiles/ · https://drop.com/talk/122308/keycap-profiles · https://tech-insider.org/cherry-vs-oem-vs-sa-keycap-profiles-2026/
- **egui can draw it.** epaint meshes carry texture coordinates (textures tile or stretch by UV), and `Shadow` draws a soft penumbra usable as a glow. Caps and Pads can be shaded with vertex-coloured meshes; no shader code is needed. https://docs.rs/epaint · https://docs.rs/crate/epaint/0.18.0/source/src/shape.rs
- **Respecting macOS settings.** `NSWorkspace.accessibilityDisplayShouldReduceMotion` is exposed in Rust by `objc2-app-kit`; Chromium and WebKit read the same property to turn animations off. https://docs.rs/objc2-app-kit/0.3.1/objc2_app_kit/struct.NSWorkspace.html · https://sources.debian.org/src/chromium/139.0.7258.127-2/ui/gfx/animation/animation_mac.mm
