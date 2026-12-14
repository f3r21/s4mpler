---
name: rust-guidelines
description: Apply Microsoft's Pragmatic Rust Guidelines to Rust design and review decisions. Use when shaping an API, error type, panic policy, unsafe or FFI code, crate or module layout, documentation, logging or performance work, and when ticket-review checks Rust standards.
---

# Rust guidelines

The full text lives at `docs/vendor/rust-guidelines/all.txt` (MIT, Microsoft; provenance in `SOURCE.md` next to it). Every guideline has an ID such as `M-PANIC-ON-BUG`.

## Use

1. List the guidelines with their line numbers: `grep -n "^## .*(M-" docs/vendor/rust-guidelines/all.txt`. Read every one whose title touches your decision.
2. Name the guideline ID in review comments and PR descriptions whenever it settles a choice.

## Precedence

This repository's ADRs and `CONTRIBUTING.md` come first, then these guidelines, then general Rust habit. Known points where the repository decides:

- **Real-time audio (ADR-0005)** wins over any guideline about allocation or panics for code reachable from the audio callback. Allocation advice (M-MIMALLOC-APPS, M-INITIAL-CAPACITY, M-MEM-REUSE) applies off the audio thread.
- **Errors**: library crates use `thiserror`, which is compatible with M-ERRORS-CANONICAL-STRUCTS; the app and `xtask` may use `anyhow` (M-APP-ERROR).
- **Tests**: the seams of ADR-0010 decide where tests go; M-TAUTOLOGICAL-TESTS agrees with CONTRIBUTING.md on where expected values come from.

When a guideline seems to conflict with a repository rule not listed here, follow the repository and raise the conflict in the issue.
