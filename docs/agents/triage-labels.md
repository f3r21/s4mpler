# Triage Labels

The skills speak in terms of five canonical triage roles. This file maps those roles to the actual label strings used in this repo's issue tracker.

| Label in mattpocock/skills | Label in our tracker | Meaning                                  |
| -------------------------- | -------------------- | ---------------------------------------- |
| `needs-triage`             | `needs-triage`       | Awaiting an agent's triage               |
| `needs-info`               | `needs-info`         | Waiting on reporter for more information |
| `ready-for-agent`          | `ready-for-agent`    | Fully specified, ready for an AFK agent  |
| `ready-for-human`          | `ready-for-human`    | Requires human implementation            |
| `wontfix`                  | `wontfix`            | Will not be actioned                     |

When a skill mentions a role (e.g. "apply the AFK-ready triage label"), use the corresponding label string from this table.

Edit the "Label in our tracker" column to match whatever vocabulary you actually use.

## Labels of this repo

These have no role in mattpocock/skills; ADR-0014 and ADR-0011 define them.

| Label                | Meaning                                                                                                   |
| -------------------- | --------------------------------------------------------------------------------------------------------- |
| `needs-decision`     | An exception waits on the maintainer, who is assigned; on a ticket, no agent starts or lands it meanwhile |
| `design-approved`    | The maintainer approved the mockups this PR adds or changes in `design/screens/<milestone>/`              |
| `in-progress`        | An agent is working on this ticket; at most 3 at once, and at most one per UI view                        |
| `snapshots-approved` | The maintainer approved the new or changed UI snapshots in this PR                                        |

How to open a `needs-decision` issue, and the Definition of Ready a ticket meets before `ready-for-agent`: `docs/agents/issue-tracker.md`.
