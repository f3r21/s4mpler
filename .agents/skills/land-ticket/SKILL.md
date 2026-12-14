---
name: land-ticket
description: Open the pull request for a finished ticket branch, wait for its required checks and merge it when green. Use when a ticket's work is done and ready to ship, or the user says "open the PR", "ship it" or "merge it".
---

# Land a ticket

One ticket per branch; the branch is done and committed. Run each `gh` and `git push` call as a plain command on its own (AGENTS.md, Issue tracker).

## 1. Check it is ready

- The ticket is labelled `ready-for-agent`: `gh issue view <N> --json labels --jq '[.labels[].name]'`. If it is still `needs-triage`, stop and tell the maintainer.
- The local check passes (AGENTS.md, Commands).
- The branch has had its bug review (AGENTS.md, Review; `/code-review` in Claude Code) and every finding is fixed, or answered in the PR body.

## 2. Open the pull request

1. `git push -u origin <branch>`
2. Write the body to `.scratch/pr-body.md` with the `pr` skill. Its first line is `Closes #<N>`.
3. `gh pr create --base master --title "<type>(<area>): <imperative subject> (#<N>)" --body-file .scratch/pr-body.md`
   Match the subject style of `git log --oneline master`, under 72 characters.

## 3. Wait for the required checks

`gh pr checks <PR> --watch --required --interval 60`

If it ends with "no checks reported" or "no required checks reported", or passes without listing every required check (AGENTS.md, Merging), GitHub has not registered all the runs of your push yet: wait 15 seconds and run it again. If that still happens after five tries, stop and tell the maintainer. Otherwise the exit code is the checks' result:

- A failure in `ci` or `m0-scenario`: read the log (`gh run view <run-id> --log-failed`), fix on the branch, push, and wait again. Both jobs run the same tests. If a test fails in only one of them, or only goes over its time limit, and your branch changes neither the test nor the code it checks, rerun it once (`gh run rerun <run-id> --failed`) and name the test in your report; if it fails again, stop and tell the maintainer. Never loosen a limit to get green: that is the maintainer's decision.
- `claude-review` with blocking findings: fix them, push, and wait again. If the fix is only in the pull request's title or body, edit it and rerun the review (`gh run rerun <run-id>`): an edit starts no run. The reviewer is not given pull request comments, so if you think a finding is wrong, stop and tell the maintainer why.
- `claude-review` red without findings: the review did not run. Rerun it once (`gh run rerun <run-id> --failed`) and wait again; if it fails again, stop and tell the maintainer.
- `ci` and `m0-scenario` red only because images you meant to change differ: take the new ones from that `ci` run (`ui-widget` skill, step 5), push, and wait again.
- `snapshot-gate` failing because snapshot files changed: stop. Only the maintainer adds `snapshots-approved` (ADR-0011). Tell them which snapshots changed.
- The same check failing three times in a row: stop and tell the maintainer what fails.

Then read the review of your last commit, even when it is green:

`gh pr view <PR> --json headRefOid,reviews --jq '.headRefOid as $head | [.reviews[] | select(.commit.oid == $head and (.body | startswith("## Claude review")))] | last | .body'`

Fix the findings that are right, in one push; after that, only a blocking finding holds the merge. A bug outside the ticket gets an issue with `needs-triage`. If the review was skipped, did not read part of the change or could not check a criterion, check that part yourself, and say in your report what you could not check.

Done when every required check is green and you have acted on the review.

## 4. Merge

`gh pr merge <PR> --merge`

Merge commit only, never `--admin`. If GitHub refuses the merge, stop and tell the maintainer why. GitHub deletes the remote branch; then run the `after-merge` skill.
