# Built by agents with two human gates

s4mpler is implemented by Claude Code with Matt Pocock's skills: each milestone is a spec issue (`to-spec` shape), split into tracer-bullet tickets (`to-tickets`), built on one integration branch by parallel subagents (`implement-spec`, `tdd`) and checked by `code-review`. The maintainer approves two things only: the acceptance criteria of every ticket, by moving it from `needs-triage` to `ready-for-agent`, and every new or changed UI snapshot, by adding the `snapshots-approved` label to the PR, which CI requires whenever snapshot files change. Every milestone also has a final verification ticket whose agent writes end-to-end scenarios that combine the milestone's features from the spec alone, without seeing the implementation, because agents that only meet visible per-feature tests tend to pass them while the combined behaviour fails.

Besides the agents' own `code-review` step, every pull request gets an automated review by Claude in CI (the `claude-review` check, added 2026-12-07): an independent second reviewer that fails the check on blocking findings. It runs on the monthly API credit that comes with the maintainer's Max plan, through workload identity federation with the linked Claude Console organization (no stored key), with auto-reload off so it can never spend beyond that credit; when the credit is empty the check passes with a notice instead of blocking.

**Note (2026-12-13).** There is no integration branch any more: each ticket is one branch and one pull request into `master`, in up to two lanes that work in parallel. The two human gates stay as they are.

**Note (2026-12-14).** ADR-0014 supersedes the acceptance-criteria gate: agents now triage tickets and approve their criteria. The snapshot gate stays as it is.

## Considered Options

- Reviewing every PR by hand: the maintainer chose not to.
- GitHub Spec Kit or OpenSpec: both work; these skills were the maintainer's choice and keep specs on the issue tracker.
