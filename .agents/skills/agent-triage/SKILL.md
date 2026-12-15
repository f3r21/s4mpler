---
name: agent-triage
description: Approve the acceptance criteria of `needs-triage` tickets without the maintainer (ADR-0014). Use when `dispatch` runs it, or when asked to triage a ticket.
---

# Agent triage

ADR-0014 lets agents approve a ticket's criteria when they follow from its **source**: for a spec ticket, its parent `Spec:` issue labelled `ready-for-agent`; for any other ticket, the spec criterion, ADR or `AGENTS.md` rule it restores, or a maintainer's decision written in its body. What the source does not say is product scope, and product scope is the maintainer's.

Run each `gh` call as a plain command on its own (`AGENTS.md`, Issue tracker). Everything you write to GitHub is project text: the body and the labels, with no disclaimer line and no AI credit (`AGENTS.md`, Credit). Raise a `needs-decision` issue as `docs/agents/issue-tracker.md` (Needs-decision issues) says.

## Which issues

Every open `needs-triage` issue you were given, or all of them (`gh issue list --label needs-triage --state open --json number,title,labels`), except one that:

- carries `needs-decision`: it waits on the maintainer;
- has an open blocker (**Count open blockers**, `docs/agents/issue-tracker.md`): triage it once its blockers close, against the code they left;
- is a UI ticket whose milestone has no screens in `design/screens/m<n>/` yet, or a UI ticket outside a spec whose views no milestone's screens show yet: it waits for design.

## Each issue

1. **Source.** Read the issue (`gh issue view <N> --json number,title,body,labels,comments,parent`) and find its source. No source: raise a `needs-decision` issue that asks for one, label the ticket `needs-decision`, and go to the next issue.

2. **Draft.** Launch a subagent with the drafter brief below, `<N>` and `<source>` filled in. It writes `.scratch/triage-<N>.md`.

3. **Check.** Launch a second, new subagent with the checker brief below. Give it the brief only: it sees the draft, never the drafter's reply or reasoning.

4. **Decide.**
   - A `Scope:` line from either subagent: raise a `needs-decision` issue that quotes the criterion and its source, and label the ticket `needs-decision`. It stays `needs-triage`.
   - A `problem` line: run steps 2 and 3 once more, adding the checker's `problem` lines to the drafter brief. Problems again: raise a `needs-decision` issue with them, and label the ticket `needs-decision`.
   - Every line `ok`: `gh issue edit <N> --body-file .scratch/triage-<N>.md`, then `gh issue edit <N> --add-label ready-for-agent --remove-label needs-triage`, and `--add-label bug` too for a bug report.

Done when every issue you took is `ready-for-agent` or `needs-decision`, or was skipped for a reason above.

## Drafter brief

> Triage issue #`<N>` of f3r21/s4mpler against its source, `<source>`. Read the issue (`gh issue view <N> --json title,body,comments`), the source, `docs/agents/issue-tracker.md` (Definition of Ready) and `docs/adr/0010-four-test-seams.md`; look at the code the issue changes. Write the issue's complete new body to `.scratch/triage-<N>.md`: keep what it asks to build; a `Touches:` line naming the crates and the views it changes; its blockers; and each acceptance criterion as one `- [ ] <ID> <criterion> (seam <k>)` item, with the source's criterion ID (`M<n>-AC-<nn>` for a spec ticket) and the ADR-0010 seam whose test checks it. A ticket outside a spec states each criterion as a plain `- [ ]` item. A UI ticket outside a spec, one whose `Touches:` line names `s4mpler-ui` or a View, also gets a `Milestone: M<n>` line: the milestone whose screens in `design/screens/m<n>/` show the views it touches (each folder's README lists them), the latest if several do. Every criterion carries the source's meaning; leave out what the source does not say. Reply with one line per criterion you added, changed or dropped, and a line `Scope: <criterion>` for each thing the issue asks for that the source does not cover.

## Checker brief

> Check the proposed body `.scratch/triage-<N>.md` of issue #`<N>` of f3r21/s4mpler against its source, `<source>`. Read the source, the issue's current body (`gh issue view <N> --json body`), `docs/agents/issue-tracker.md` (Definition of Ready) and `docs/adr/0010-four-test-seams.md`. For each `- [ ]` item, check that it follows from the source (find the sentence or ID it comes from), that its ID is the source's, and that a test at the seam it names can check it. Check the `Touches:` line against the code the ticket changes; for a UI ticket outside a spec, check that its `Milestone: M<n>` line names the latest milestone whose screens in `design/screens/m<n>/` show the views it touches. Reply with one line per item: `ok <ID>` or `problem <ID>: <why>`; then `problem Touches: <why>` or `problem Milestone: <why>` if needed, and a line `Scope: <item>` for each item that changes product scope.
