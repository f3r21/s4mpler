# Built by agents with two human gates

s4mpler is implemented by Claude Code with Matt Pocock's skills: each milestone is a spec issue (`to-spec` shape), split into tracer-bullet tickets (`to-tickets`), built on one integration branch by parallel subagents (`implement-spec`, `tdd`) and checked by `code-review`. The maintainer approves two things only: the acceptance criteria of every ticket, by moving it from `needs-triage` to `ready-for-agent`, and every new or changed UI snapshot, by adding the `snapshots-approved` label to the PR, which CI requires whenever snapshot files change. Every milestone also has a final verification ticket whose agent writes end-to-end scenarios that combine the milestone's features from the spec alone, without seeing the implementation, because agents that only meet visible per-feature tests tend to pass them while the combined behaviour fails.

## Considered Options

- Reviewing every PR by hand: the maintainer chose not to.
- GitHub Spec Kit or OpenSpec: both work; these skills were the maintainer's choice and keep specs on the issue tracker.
