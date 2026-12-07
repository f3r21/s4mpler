# M0 tickets (draft, awaiting maintainer approval)

Tracer-bullet tickets for `Spec: M0 Walking skeleton`. Publish each as a sub-issue of the spec issue, labelled `needs-triage`, in this order. The maintainer approves the acceptance criteria by relabelling to `ready-for-agent`.

Frontier at start: 01. After 01: 02, 05, 06 in parallel. After 02: 03, 04.

---

## 01: Repository scaffold with green CI

**What to build:** A Cargo workspace with `s4mpler-engine`, `s4mpler-app` and `xtask`, the licence files, `deny.toml`, `rust-toolchain.toml`, `cargo xtask ci`, the CI workflow on macOS Apple Silicon, and the snapshot-approval check. The app crate builds a binary that opens an empty window.

**Blocked by:** None (can start immediately).

- [ ] M0-AC-01
- [ ] M0-AC-02
- [ ] M0-AC-03
- [ ] M0-AC-13 (tested with a throwaway PR that touches a file under `snapshots/`)
- [ ] The GitHub labels `snapshots-approved` and the five triage labels exist in the repo.
- [ ] `rust-toolchain.toml` and the workspace `rust-version` follow the M0 spec (current stable from `rustup check`, with `rustfmt`, `clippy`, `rust-analyzer`, `rust-src`), and every dependency was added with `cargo add`.

## 02: Press `1`, hear the test sound

**What to build:** The first end-to-end path. The engine plays one Pad with the generated test sound; the app maps the `1` key to it on the default output device. Both test seams exist with one test each: the offline render golden test and the simulated-device app test with a window snapshot.

**Blocked by:** 01

- [ ] M0-AC-04
- [ ] M0-AC-05
- [ ] M0-AC-06
- [ ] M0-AC-07
- [ ] M0-AC-08 (the snapshot PR carries `snapshots-approved`, added by the maintainer)

## 03: Bundle, sign and release

**What to build:** `cargo xtask bundle` producing an ad-hoc signed `s4mpler.app`, the tag-triggered release workflow, and the README.

**Blocked by:** 02

- [ ] M0-AC-11
- [ ] M0-AC-12 (tested with a pre-release tag such as `v0.0.1-rc.1`)
- [ ] M0-AC-14

## 04: Real-time guards

**What to build:** Allocation guards around engine processing in tests, and the nightly RealtimeSanitizer workflow with its self-check probe.

**Blocked by:** 02

- [ ] M0-AC-09
- [ ] M0-AC-10

## 05: Spike: record system audio from an ad-hoc signed build

**What to build:** A throwaway prototype (`prototype` skill) that records system audio through cpal on macOS 14.6+, run on the maintainer's Mac. The result is a cited note in `docs/research/` and a go/no-go comment on this ticket. If the answer is no-go, the note proposes the alternative.

**Blocked by:** 01

- [ ] M0-AC-15
- [ ] The maintainer has run the prototype once and accepted (or refused) the permission prompt; the note records which.

## 06: Spike: Signalsmith Stretch through FFI

**What to build:** A throwaway `s4mpler-stretch` prototype that compiles Signalsmith Stretch (pinned commit) with the `cc` crate, stretches a generated 4-bar 120 BPM loop to 100 BPM in CI, and reports timing. The result is a note in `docs/research/` and a go/no-go comment.

**Blocked by:** 01

- [ ] M0-AC-16

## 07: M0 verification

**What to build:** An agent that has not seen the implementation writes the end-to-end scenario from the M0 spec alone (Testing Decisions), runs it, and reports any gap as a new ticket.

**Blocked by:** 02, 03, 04

- [ ] The scenario passes on a clean checkout in CI.
- [ ] Every M0 acceptance criterion maps to at least one passing test or a recorded spike note.
