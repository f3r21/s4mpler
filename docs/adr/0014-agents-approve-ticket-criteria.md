# Agents approve ticket criteria; the maintainer decides product and design

Accepted 2026-12-14 by the maintainer.

Under ADR-0011 the maintainer approved the acceptance criteria of every ticket. On the 49 single-ticket pull requests merged from 2026-12-07 to 2026-12-15, the wait from `needs-triage` to `ready-for-agent` was 43 % of the summed lead time (median 0.84 h, p85 13.2 h). The maintainer's time is better spent on product and design, so agents now triage tickets and approve their acceptance criteria. A ticket's criteria must follow from its approved spec; a ticket that needs more than its spec says goes back to the spec, which is the maintainer's.

The maintainer decides three things:

- a milestone spec, by labelling its spec issue `ready-for-agent`;
- its mockups, by labelling the pull request that adds or changes `design/screens/<milestone>/` with `design-approved`;
- UI snapshots, by labelling the pull request with `snapshots-approved`, unchanged from ADR-0011.

At most 3 tickets are in progress at once, and at most one per UI view, so parallel work stays small enough to land without conflicts.

A circuit breaker opens a `needs-decision` issue when any of these happens:

- a milestone has more than 50 % more tickets than its first cut;
- a ticket is still unmerged more than 8 h after it became `ready-for-agent`;
- the same required check fails 3 times in a row on one pull request.

Exceptions reach the maintainer only as `needs-decision` issues assigned to them. Agents never write long reports in the terminal or the chat: an agent's final message is one line with a link, and the details live on GitHub, where the maintainer reads them when they decide.

## Considered Options

- The maintainer approving every ticket's criteria (ADR-0011): it kept a human on every ticket, and was dropped because the wait for that approval was the largest single share of lead time.
- Agents also approving specs and mockups: rejected, because what s4mpler is and how it looks are the maintainer's decisions.
