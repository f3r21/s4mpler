# Skills in this folder

This folder is the single home of the project's agent skills. Antigravity reads it directly; Claude Code reads it through the `.claude/skills` symlink.

## Project skills

Owned by this repository; edit them like code.

- `rust-ground-truth`: how to confirm crate and std APIs, versions and features.
- `rust-guidelines`: how to apply the vendored Pragmatic Rust Guidelines.
- `ui-widget`: how to build UI from the design system in `design/` (ADR-0012).
- `land-ticket`: open a ticket's pull request, wait for the required checks, merge when green.
- `after-merge`: return the clone to a clean, current `master` after a merge.
- `dispatch`: one dispatcher pass: triage new tickets, launch `ticket-implementer` (`.claude/agents/`) on the next ones, trip the circuit breaker (ADR-0014).
- `agent-triage`: approve a `needs-triage` ticket's criteria from its spec, with a drafting and an independent checking subagent (ADR-0014).

## Vendored from mattpocock/skills

- Source: https://github.com/mattpocock/skills at commit `3e16bfae7f8810fc16e49adce5e7fe0773c79762` (2026-12-06)
- Licence: MIT, see `LICENSE-mattpocock-skills`
- Refresh: `scripts/sync-vendored.sh skills <commit-sha>`, then review the diff. Edit them only through a refresh, so local changes are never lost.

- `skills/engineering/code-review`, installed as `ticket-review`: upstream's name hides Claude Code's built-in `/code-review`. `scripts/sync-vendored.sh` renames it and rewrites the other vendored skills' references.
- `skills/engineering/codebase-design`
- `skills/engineering/diagnosing-bugs`
- `skills/engineering/domain-modeling`
- `skills/engineering/grill-with-docs`
- `skills/engineering/implement`
- `skills/engineering/implement-spec`
- `skills/engineering/improve-codebase-architecture`
- `skills/engineering/pr`
- `skills/engineering/prototype`
- `skills/engineering/setup-matt-pocock-skills`
- `skills/engineering/tdd`
- `skills/engineering/to-spec`
- `skills/engineering/to-tickets`
- `skills/engineering/triage`
- `skills/productivity/grill-me`
- `skills/productivity/grilling`
- `skills/productivity/handoff`
- `skills/productivity/writing-for-agents`
