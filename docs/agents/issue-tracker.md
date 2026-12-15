# Issue tracker: GitHub

Issues and specs for this repo live as GitHub issues in `f3r21/s4mpler`. Use the `gh` CLI for all operations.

## Project conventions (read first)

- **Specs**: one issue per milestone, titled `Spec: M<n> <name>`. Publish it with no triage label, even where `to-spec` says to add `ready-for-agent`: the maintainer approves it by adding that label (ADR-0014). Its body follows the `to-spec` template plus an Acceptance Criteria section in EARS form with stable IDs (`M1-AC-07`). Notes that settle what the spec left open go into its body too, not only into a comment.
- **Tickets**: publish every ticket with `needs-triage`, not `ready-for-agent`. An agent triages it and approves its acceptance criteria by relabelling it `ready-for-agent` once it meets the Definition of Ready below; until then no agent starts it. The criteria must follow from the approved spec. Write what triage decides (criteria added or changed, questions settled) into the issue body before that, not only into a comment or an agent brief: the label approves the body, and the CI review reads only the bodies of the ticket and its spec.
- **In progress**: the agent that starts a ticket labels it `in-progress`. At most 3 tickets carry it at once, and at most one per UI view.
- **Mockups**: a PR that adds or changes files under `design/screens/<milestone>/` needs the `design-approved` label, which only the maintainer adds.
- **UI snapshots**: a PR that adds or changes files under a `snapshots/` directory needs the `snapshots-approved` label, which only the maintainer adds. CI fails without it.
- **Milestones**: tickets of a milestone are sub-issues of its spec issue.

## Definition of Ready

A ticket is ready, and may become `ready-for-agent`, when:

- it has acceptance criteria, at least one `- [ ]` item;
- for a spec ticket, one whose parent is a `Spec:` issue (its GitHub parent issue or, without one, the `Part of #<n>` line at the top of its body), every criterion has an `M<n>-AC-<nn>` ID and names its ADR-0010 seam; other tickets (harness, docs, bugs outside a spec) need neither;
- its blockers are closed (**Count open blockers** below prints 0);
- for a UI ticket, approved screens for it exist in `design/screens/<milestone>/`, for the milestone of its IDs in a spec ticket; a UI ticket outside a spec has a `Milestone: M<n>` line in its body, and this condition applies to it as to a spec ticket, for the milestone that line names;
- it carries no `needs-decision`;
- its body has a `Touches:` line naming the crates and views it changes.

Every other condition applies to both kinds of ticket. The `ticket-ready` check applies this list to every issue a pull request closes; `scripts/ticket-ready.sh` says how it reads each item. Write each criterion as one `- [ ]` item; in a spec ticket, with its ID and its seam (`- [ ] M3-AC-07 … (seam 3)`).

## Needs-decision issues

An exception reaches the maintainer only as a `needs-decision` issue assigned to them (ADR-0014). Open one when a skill says so or the circuit breaker trips (`AGENTS.md`, Exceptions). To open or update one:

1. Look for an open one on the same ticket or PR: `gh issue list --label needs-decision --state open --json number,title,body`. If there is one, add a comment to it instead of a new issue.
2. Otherwise write the body to `.scratch/decision.md`: what happened, the options, and links to the ticket, PR or run. A few lines; the maintainer decides from it.
3. `gh issue create --title "Decision: <what to decide>" --label needs-decision --assignee f3r21 --body-file .scratch/decision.md`
4. If the decision blocks a ticket, label that ticket `needs-decision` too, so no agent starts or lands it until the maintainer removes it.

## Conventions

- **Create an issue**: `gh issue create --title "..." --body "..."`. For a body of several lines, here or in a comment, write it to a file under `.scratch/` and pass `--body-file <file>`: a heredoc keeps the call inside Claude Code's sandbox, where `gh` has no login.
- **Read an issue**: `gh issue view <number> --json number,title,body,labels,comments`.
- **List issues**: `gh issue list --state open --json number,title,body,labels,comments --jq '[.[] | {number, title, body, labels: [.labels[].name], comments: [.comments[].body]}]'` with appropriate `--label` and `--state` filters.
- **Make an issue a sub-issue of a parent**: `gh issue create --parent <parent> ...`, or `gh issue edit <parent> --add-sub-issue <child>` afterwards (`gh` 2.94+). Older `gh`: `gh api --method POST repos/<owner>/<repo>/issues/<parent>/sub_issues -F sub_issue_id=<child-db-id>` (database id, as in **Blocking** below). Without sub-issues, put `Part of #<parent>` at the top of the child body.
- **Blocking**: GitHub's **native issue dependencies**, the canonical, UI-visible representation. Add an edge with `gh issue create --blocked-by <n>,<n> ...` or `gh issue edit <child> --add-blocked-by <blocker>` (`gh` 2.94+). Older `gh`: `gh api --method POST repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by -F issue_id=<blocker-db-id>`, where `<blocker-db-id>` is the blocker's numeric **database id** (`gh api repos/<owner>/<repo>/issues/<n> --jq .id`, _not_ the `#number` or `node_id`). Where dependencies aren't available, fall back to a `Blocked by: #<n>, #<n>` line at the top of the child body. A ticket is unblocked when every blocker is closed.
- **Count open blockers**: `gh api repos/<owner>/<repo>/issues/<n> --jq .issue_dependencies_summary.blocked_by` (open blockers only; 0 means startable). `gh issue view <n> --json blockedBy` also lists closed blockers, so filter it: `--jq '[.blockedBy.nodes[] | select(.state == "OPEN")] | length'`.
- **Comment on an issue**: `gh issue comment <number> --body "..."`
- **Apply / remove labels**: `gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- **Close**: post the explanation with `gh issue comment <number> --body "..."`, then `gh issue close <number>`. On an already-closed issue, `gh issue close --comment` drops the comment and still exits 0.

Infer the repo from `git remote -v`; `gh` does this automatically when run inside a clone.

File issues only into the user's own repo. Never file into `mattpocock/skills` (the repo these skills come from) unless the user owns it. In a fork, `gh` can default to the upstream parent, so before the first `gh issue create` of a session, check the target with `gh repo view --json nameWithOwner` and confirm it with the user if it is not their repo.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

When set to `yes`, PRs run through the same labels and states as issues, using the `gh pr` equivalents:

- **Read a PR**: `gh pr view <number>`, then `gh pr view <number> --comments` (off a TTY, `--comments` prints only the comments, not the body), and `gh pr diff <number>` for the diff.
- **List external PRs for triage**: `gh api --paginate 'repos/{owner}/{repo}/pulls?state=open' --jq '.[] | select(.author_association | IN("OWNER","MEMBER","COLLABORATOR") | not) | {number, title, author: .user.login, author_association, labels: [.labels[].name]}'`.
- **Comment / label / close**: `gh pr comment`, `gh pr edit --add-label`/`--remove-label`, `gh pr close`.

GitHub shares one number space across issues and PRs, so a bare `#42` may be either: resolve with `gh pr view 42` and fall back to `gh issue view 42`.

## When a skill says "publish to the issue tracker"

Create a GitHub issue.

## When a skill says "fetch the relevant ticket"

Read it as in **Read an issue** above.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue with **child** issues as tickets.

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body. `gh issue create --label wayfinder:map`.
- **Child ticket**: an issue linked to the map as a GitHub sub-issue (see **Make an issue a sub-issue of a parent**). Where sub-issues aren't enabled, add the child to a task list in the map body and put `Part of #<map>` at the top of the child body. Labels: `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once claimed, the ticket is assigned to the driving dev.
- **Blocking**: see **Blocking** under Conventions.
- **Frontier query**: list the map's open sub-issues with no assignee and no open blocker, in map order; the first wins. `gh api --paginate repos/{owner}/{repo}/issues/<map>/sub_issues --jq '.[] | select(.state == "open" and (.assignees | length) == 0 and .issue_dependencies_summary.blocked_by == 0) | "#\(.number) \(.title)"'`. Without sub-issues, read the children from the map's task list instead, and drop any with an assignee or an open issue in its `Blocked by` line.
- **Claim**: `gh issue edit <n> --add-assignee @me`, the session's first write.
- **Resolve**: `gh issue comment <n> --body "<answer>"`, then `gh issue close <n>`, then append a context pointer (gist + link) to the map's Decisions-so-far.
