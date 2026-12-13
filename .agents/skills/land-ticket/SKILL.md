---
name: land-ticket
description: Open the pull request for a finished ticket branch, wait for its required checks and merge it when green. Use when a ticket's work is done and ready to ship, or the user says "open the PR", "ship it" or "merge it".
---

# Land a ticket

One ticket per branch; the branch is done and committed. Run each `gh` and `git push` call as a plain command on its own (AGENTS.md, Issue tracker).

## 1. Check it is ready

- The ticket is labelled `ready-for-agent`: `gh issue view <N> --json labels --jq '[.labels[].name]'`. If it is still `needs-triage`, stop and tell the maintainer.
- `cargo xtask ci` passes (in Claude Code's sandbox, see AGENTS.md, Commands, for the GPU snapshot tests).
- The branch has had its bug review (AGENTS.md, Review; `/code-review` in Claude Code) and every finding is fixed, or answered in the PR body.

## 2. Open the pull request

1. `git push -u origin <branch>`
2. Write the body to `.scratch/pr-body.md` with the `pr` skill. Its first line is `Closes #<N>`.
3. `gh pr create --base master --title "<type>(<area>): <imperative subject> (#<N>)" --body-file .scratch/pr-body.md`
   Match the subject style of `git log --oneline master`, under 72 characters.

## 3. Wait for the required checks

`gh pr checks <PR> --watch --required`

- A failure in `ci` or `m0-scenario`: read the log (`gh run view <run-id> --log-failed`), fix on the branch, push, and wait again.
- `claude-review` (the `ticket-review` skill) with blocking findings: fix them or answer each in a PR comment, push, and wait again.
- `snapshot-gate` failing because snapshot files changed: stop. Only the maintainer adds `snapshots-approved` (ADR-0011). Tell them which snapshots changed.
- The same check failing three times in a row: stop and tell the maintainer what fails.

Done when every required check is green.

## 4. Merge

`gh pr merge <PR> --merge`

Merge commit only, never `--admin`. If GitHub refuses the merge, stop and tell the maintainer why. GitHub deletes the remote branch; then run the `after-merge` skill.
