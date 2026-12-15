# s4mpler

s4mpler is an open-source sampler and beat-making app for macOS in the spirit of the SP-404 and Koala Sampler. You import or record **Sources**, cut them into **Chops**, play them on 64 **Pads** from the computer keyboard, sequence them into **Patterns** and a **Song**, and export the result. It is a standalone app only (no plugin), written entirely in Rust, built mostly by coding agents, and maintained by @f3r21.

## Read before you work

- `GLOSSARY.md`: the domain language. Name code, tests, issues and commits with its terms.
- `docs/adr/`: decisions and constraints. When your work contradicts an ADR, say so in the issue or PR instead of overriding it.
- `docs/specs/v1-overview.md`: v1 scope, milestones, non-functional targets and the module map.
- The spec issue of the milestone you are working on, and its tickets (see Issue tracker below).
- `CONTRIBUTING.md`: coding standards. The `ticket-review` skill checks changes against it.
- `docs/research/`: cited background on the stack and on the process. Reach for it when a decision's rationale matters.
- `docs/agents/tooling.md`: how Claude Code and Antigravity are set up here (skills, MCP servers, rust-analyzer). Reach for it when a tool or skill seems missing.
- `design/`: the design system (tokens, one guideline per component, fonts). Read `design/README.md` before any UI work.

## Rust: verify, don't remember

Your knowledge of crate APIs, feature flags and versions is older than this repository's `Cargo.lock`. Before relying on any external API, confirm it with the `rust-ground-truth` skill; add dependencies only with `cargo add`, never by typing a version. For design and review choices, use the `rust-guidelines` skill.

## Rules that are easy to break

- **Real-time audio thread.** Code reachable from the audio callback never allocates, frees, locks, blocks, does I/O, logs, or calls into the UI or Objective-C. See ADR-0005; tests enforce it.
- **Test seams.** Tests live only at the five seams of ADR-0010. A test at any other seam needs the maintainer's approval first. An engine test may drive `Engine` directly, without asking, where the offline render can't express the case or return what the test checks, as the note in ADR-0010 says.
- **Dependencies.** Every dependency (model weights included) is MIT, Apache-2.0, BSD, ISC, zlib, MPL-2.0 or Unicode-3.0, and `cargo deny check` passes; bundled font files may also be SIL OFL 1.1. See ADR-0008.
- **Language.** Code, comments, docs, issues, commits and PRs are in English.
- **Human gates.** Three things need the maintainer: a milestone spec (they label its spec issue `ready-for-agent`), its mockups (they label the PR that adds or changes `design/screens/<milestone>/` with `design-approved`) and every new or changed UI snapshot (the PR needs the `snapshots-approved` label). Agents triage tickets and approve their acceptance criteria, which must follow from the approved spec: a ticket starts as `needs-triage` and becomes `ready-for-agent` when it meets the Definition of Ready in `docs/agents/issue-tracker.md`. At most 3 tickets are `in-progress` at once, and at most one per UI view. Everything else, including merging a green PR, proceeds without a human. See ADR-0014.
- **Exceptions.** An exception reaches the maintainer only as a `needs-decision` issue assigned to them (`docs/agents/issue-tracker.md`). Open one when the circuit breaker trips: a milestone has more than 50 % more tickets than its first cut, a ticket is still unmerged more than 8 h after it became `ready-for-agent`, or the same required check fails 3 times in a row on one PR.
- **Final message.** Your final message is one line with a link (the PR, the issue). The details belong on GitHub, in the PR, the issue or a comment.
- **Review.** Before opening a pull request, review the branch for bugs and fix the findings, or answer them in the PR body (in Claude Code: `/code-review`, see `CLAUDE.md`). CI's `claude-review` then checks it against `CONTRIBUTING.md` and the ticket with the `ticket-review` skill. The `land-ticket` skill opens, watches and merges the PR; `after-merge` cleans up the clone.
- **Merging.** A ruleset on `master` requires the `ci`, `m0-scenario`, `snapshot-gate` and `claude-review` checks. Land every change through a pull request whose required checks are green; the `land-ticket` skill says what to do about a red one. If it tells you to stop, or GitHub refuses the merge, open or update a `needs-decision` issue. Never merge with `gh pr merge --admin` and never push to `master` directly.
- **UI.** Every colour, size and font comes through `s4mpler-ui`: colours and part settings from the active Kit (ADR-0013), sizes and type from `design/tokens.json`; never write a literal one in a view. Every widget follows its guideline in `design/components/` and has a gallery story per state (ADR-0012); the `ui-widget` skill walks through it. The approved screens in `design/screens/<milestone>/` show layout. Where a spec, a guideline and a screen disagree, the spec wins, then the guideline; flag the mismatch.

## How to work here

- **Decisions.** Settle technical choices yourself: investigate, choose, and say in the PR what you chose and why. Ask the maintainer, with a `needs-decision` issue, only when these rules or a skill leave the decision to them, the answer changes what the ticket asks for, or it can't be undone.
- **Credit.** Commits, PRs, issues and comments carry no AI credit: no AI author or co-author, trailer or "Generated by" line, even when a tool or a skill adds one. Outside contributors still name their agent in the PR description (`CONTRIBUTING.md`).

## Commands

`cargo xtask --help` lists the build, bundle, sign and check commands. CI runs the same commands; see `.github/workflows/`.

In Claude Code's sandbox the local check is `cargo xtask ci --sandbox`: what CI runs, without what the sandbox can't run or judge (the tests that render with the GPU, the time limits and the advisories database). CI runs those. Elsewhere on a Mac, it is `cargo xtask ci`.

On Linux (a cloud container) `s4mpler-app` does not compile, because `objc2` supports only Apple platforms, and there is no GPU. The local check there is `cargo fmt --all --check`, then clippy and the tests of the crates you changed with `-p <crate>`; for `s4mpler-ui`, those of `s4mpler-gallery`. Skip the tests in `GPU_TESTS` (`xtask/src/main.rs`); CI checks the rest.

## Agent skills

Skills live in `.agents/skills/` (Claude Code reads them through the `.claude/skills` symlink). `.agents/skills/VENDORED.md` lists which are vendored and how to refresh them.

### Issue tracker

Issues and specs live in GitHub Issues of `f3r21/s4mpler`, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

Claude Code's sandbox lets gh reach its login, and git push, fetch and pull reach GitHub, only when the whole Bash call is that one command (see docs/agents/tooling.md): run each as a plain command, without &&, pipes, $(...), cd or redirects, and use --jq instead of piping gh to jq.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`; and this repo's own: `needs-decision`, `design-approved`, `in-progress`, `snapshots-approved`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
