# MIT OR Apache-2.0, permissive dependencies only

All s4mpler code is dual-licensed MIT OR Apache-2.0. Dependencies must be MIT, Apache-2.0, BSD, ISC, zlib or MPL-2.0 (file-level copyleft, needed for Symphonia); GPL, LGPL and AGPL are rejected, which excludes aubio, Essentia and Rubber Band. Model weights and bundled sounds count as dependencies. `cargo deny check` enforces the code part in CI. GPL code may be read for ideas but never copied into s4mpler: the slicer INTERSECT (GPLv3) is such a reference.

Amended 2026-12-07 by ADR-0012: font files bundled in the app may also be SIL OFL 1.1. They ship unmodified, with their licence file, and are listed in `design/fonts/README.md`.

Amended 2026-12-07: dependencies may also be Unicode-3.0. It is permissive and OSI-approved, and it is unavoidable: unicode-ident, under every proc macro, uses it. One allow-list entry in `deny.toml` replaces the per-crate exceptions. "BSD" above means the variants `deny.toml` accepts: BSD-1-Clause, BSD-2-Clause and BSD-3-Clause.
