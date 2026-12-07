# Milestone specs

Drafts of the milestone spec issues, in the `to-spec` template plus an Acceptance Criteria section in EARS form. Read `v1-overview.md` first: it holds scope, non-functional targets, cross-cutting decisions and the module map that every spec relies on.

| File | Issue title | State |
|---|---|---|
| `m0-walking-skeleton.md` | Spec: M0 Walking skeleton | Published as #1; tickets M0-01 to M0-08 are its sub-issues |
| `m1-chops.md` | Spec: M1 Chops | Ready to publish; mockups approved 2026-12-07 |
| `m2-sequencer.md` | Spec: M2 Sequencer | Ready to publish; needs approved mockups before UI tickets |
| `m3-export.md` | Spec: M3 Export | Ready to publish; needs approved mockups before UI tickets |
| `m4-recording.md` | Spec: M4 Recording | Depends on the M0 system-audio spike |
| `m5-analysis-and-stretch.md` | Spec: M5 Analysis and stretch | Depends on the M0 Signalsmith spike |
| `m6-master-fx.md` | Spec: M6 Master FX | Ready to publish; needs approved mockups before UI tickets |
| `m7-kits.md` | Spec: M7 Kits | Ready to publish; needs approved mockups before UI tickets |

## Lifecycle

1. Publish a spec as a GitHub issue labelled `ready-for-agent` (see `docs/agents/issue-tracker.md`), with the body of its file.
2. Cut its tickets with `/to-tickets` when the milestone starts, not earlier, so they are written against the code that exists by then. Tickets are published `needs-triage`; the maintainer approves each one's acceptance criteria.
3. Once a spec is published, the issue is the source of truth. Replace the draft file's content with a link to the issue in the next commit, and keep `v1-overview.md` up to date instead.

## Acceptance criteria

- IDs are stable: `M<milestone>-AC-<nn>`. Never renumber; retire an ID by striking it through in the issue with a reason.
- Every criterion is checkable by a test at one of the seams of ADR-0010, by a benchmark, or, for spikes, by a note.
- Each milestone ends with a verification ticket whose agent works from the spec alone and writes scenarios that combine features (ADR-0011).
