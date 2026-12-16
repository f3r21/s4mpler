---
name: dispatch
description: One dispatcher pass, from GitHub alone - triage new tickets, launch ticket-implementer on the next ones, trip the circuit breaker; `--dry-run` only reports. Use on a `/dispatch` prompt, including one that `/loop` sends, or when asked for a dispatch pass.
---

# Dispatch

One pass over `f3r21/s4mpler`. The dispatcher keeps no state of its own: every pass reads labels, sub-issues, blockers and runs from GitHub again, so a pass can start at any time and pick up where the last one ended. `CLAUDE.md` (Dispatcher) says how passes repeat.

With `--dry-run`, run only the commands that read; where a step would write to GitHub or launch a subagent, add a line to the report instead: the issue, what it would do, and why. An issue that step 1 would triage counts as startable in steps 2 and 3, marked `if triage approves`.

Start each pass with `git pull --ff-only origin master`, so the screens, spec drafts and code that triage reads are those of `master`. Run each `gh` and `git` call as a plain command on its own (`AGENTS.md`, Issue tracker). Raise a `needs-decision` issue as `docs/agents/issue-tracker.md` (Needs-decision issues) says, without the ticket label of its step 4 unless this skill asks for it.

## Terms

- **Active milestone**: the open `Spec: M<n>` issue labelled `ready-for-agent` with the lowest `<n>`: `gh issue list --state open --label ready-for-agent --search "Spec: in:title" --json number,title --jq '.[] | select(.title | startswith("Spec: M"))'`.
- **Its tickets**: the spec's sub-issues: `gh api --paginate repos/f3r21/s4mpler/issues/<spec>/sub_issues --jq '.[] | {number, title, state, created_at, labels: [.labels[].name], blockers: .issue_dependencies_summary.blocked_by, body}'`.
- **Startable**: open, labelled `ready-for-agent`, neither `in-progress` nor `needs-decision`, with 0 open blockers.
- **Views of a ticket**: the views and windows its `Touches:` line names (`Play View`, `Export window`).
- **In progress**: `gh issue list --label in-progress --state open --json number,title,body`.

## 0. Worktrees

Remove the worktrees finished agents leave behind. `git worktree list --porcelain` prints one block per worktree; a candidate is a block whose `worktree` path ends in `/.claude/worktrees/agent-<id>`, with a `detached` line and no `locked` line. A worktree on a branch is never removed, so a running agent's is safe: an agent stays on its branch until `after-merge`, its last step, and while it runs Claude Code locks its worktree (`locked claude agent agent-<id> ...`), which covers `after-merge` too.

Remove a candidate only when `git -C <path> status --porcelain` prints nothing, `git merge-base --is-ancestor <HEAD> origin/master` exits 0, with `<HEAD>` from its block, and the sandbox check passes. `git worktree remove` deletes the worktree folder `<path>` and its git folder `<gitdir>`, from `git -C <path> rev-parse --absolute-git-dir`, each with everything in it, entry by entry, and gives up on a folder at the first entry it cannot delete: a removal the sandbox refuses leaves the worktree half deleted (#206). The sandbox check shows that the sandbox lets the removal delete all of it; run its parts in this order and stop at the first that fails: `test -w` exits 0 on the folder that holds `<path>` (`.claude/worktrees`), then on the folder that holds `<gitdir>` (`.git/worktrees`), then this exits 0 and prints nothing; each line it prints is an entry the sandbox keeps read-only, and an error is a folder it cannot read:

```
find <path> <gitdir> -exec sh -c 'for f do test -w "$f" || echo "$f"; done' sh {} +
```

Then `git worktree remove <path>`, without `--force`. After the last one, `git worktree prune`, then `git branch -d worktree-agent-<id>` for each removed worktree whose branch `git branch --list worktree-agent-<id>` shows, never `-D`; in the sandbox it prints `could not lock config file .git/config` and still deletes the branch.

A candidate that fails the sandbox check is skipped: run no `git worktree remove` on it, and name it in the report with the first path the check found read-only. When git refuses a removal, skip that worktree and name it in the report too. Neither raises a `needs-decision` issue. Dry run: list the worktrees a pass would remove, and remove none.

## 1. Triage

Run the `agent-triage` skill on the open `needs-triage` issues. Dry run: list them, each with what `agent-triage` would do or why it would skip it.

## 2. Pick

Build one ordered list of startable issues, tier by tier, oldest first within a tier:

1. **Red master or broken harness**: a workflow whose latest run on `master` failed, scheduled ones included. Take the latest run on `master` of each workflow that ended in `success` or `failure`: `gh run list --branch master --limit 50 --json workflowName,conclusion,url,createdAt`. For each whose latest is `failure`, its ticket is the open issue titled `<workflow> fails on master`. If there is none, and no newer run of that workflow on `master` is queued or in progress (a fix may have just merged), open it with labels `bug` and `needs-triage`, the run link in the body, and the criterion `- [ ] <workflow> passes on master`; it enters the list once triaged.
2. **Bugs** in the merged work of the active milestone: issues labelled `bug` that are its tickets or name one of its `M<n>-AC-` IDs.
3. **Tickets** of the active milestone.
4. **Next spec.** When the active milestone has 3 or fewer open tickets, or each open one is a UI ticket waiting for design (`agent-triage`, Which issues), and no issue, open or closed, is titled `Decision: approve the spec and screens of M<n+1>`: raise that one issue. Its body is the draft `docs/specs/m<n+1>-*.md`, followed by **Screens needed**: each view or window its UI criteria change, with the states to draw. It launches nothing.
5. **Other ready issues**, last, so they get only the slots tiers 1 to 3 leave free: the startable issues in none of those tiers, specs and `Decision:` issues left out: `gh api --paginate "repos/f3r21/s4mpler/issues?state=open&labels=ready-for-agent&per_page=100" --jq '.[] | select(.pull_request == null and (.title | test("^(Spec|Decision):") | not)) | {number, title, labels: [.labels[].name], blockers: .issue_dependencies_summary.blocked_by, body}'`. Oldest `ready-for-agent` label first: the date the waiting breaker of step 4 reads. An issue of no milestone has no growth breaker to trip in step 3.

## 3. Launch

While fewer than 3 issues are in progress, take the next issue of the list:

- If a view of it is a view of an issue in progress, skip it and say so in the report.
- If its milestone trips the growth breaker of step 4, or has an open growth decision, skip it; step 4 raises the decision.
- Otherwise `gh issue edit <N> --add-label in-progress`, count it as in progress, and launch the `ticket-implementer` subagent with `<N>` as its whole prompt.

Done when 3 issues are in progress or the list is used up.

## 4. Circuit breaker

ADR-0014 trips on three things. On a trip, raise its `needs-decision` issue; if one with that title is open, add a comment that names each issue or pull request it does not name yet.

- **Growth.** The active milestone's tickets, open and closed, number more than 1.5 times its first cut: the tickets created within 1 h of its oldest. Title `Decision: M<n> has more than 50 % more tickets than its first cut`.
- **Waiting.** An open issue labelled `ready-for-agent` and not `needs-decision`, other than a spec, got that label more than 8 h ago: the last line of `gh api --paginate repos/f3r21/s4mpler/issues/<N>/events --jq '.[] | select(.event == "labeled" and .label.name == "ready-for-agent") | .created_at'`. Title `Decision: tickets unmerged 8 h after ready-for-agent`.
- **Failing check.** On an open pull request (`gh pr list --state open --json number,headRefName`), the last 3 runs of one required workflow (`ci`, `snapshot-gate`, `claude-review`) all ended in `failure`: `gh run list --branch <headRefName> --workflow <workflow> --limit 3 --json conclusion`. Title `Decision: <workflow> failed 3 times in a row on #<PR>`.

## Report

Dry run: one line per issue looked at: its tier, `#<N>`, what the pass would do, and why; then the in-progress count, each breaker trip and the worktrees step 0 would remove. A real pass ends with one line: the issues it launched and the `needs-decision` issues it raised, as links, and the worktrees it removed or skipped.
