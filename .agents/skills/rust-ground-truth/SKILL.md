---
name: rust-ground-truth
description: Confirm the real API, version and features of a Rust crate or std item before relying on it. Use before writing code that calls an API you have not verified in this session, when adding or upgrading a dependency, when choosing crate features, or when a compile error suggests an API changed.
---

# Rust ground truth

Your memory of Rust crates is out of date by default. Treat every remembered signature, feature flag and version number as a hypothesis until a source below confirms it. The compiler has the last word.

## Sources, in order

Stop at the first source that answers the question.

1. **The lockfile.** `Cargo.lock` holds the exact version this workspace builds with; `cargo tree -i <crate> --depth 0` prints it.
2. **The locked crate's own source.** `cargo metadata --format-version 1` gives each package's `manifest_path`. Read `src/`, `examples/`, the README and the CHANGELOG next to it: that is the code you compile against.
3. **The `rust-docs` MCP server** (docsrs-mcp): items, signatures and `impl` blocks of a crate. Always pass `version`, copied from step 1; without it the server may answer for the latest release instead.
4. **docs.rs at that exact version**: `https://docs.rs/<crate>/<version>/<crate>/`. Use the `latest` URL only for a crate that is not in `Cargo.lock` yet.
5. **The standard library** of the pinned toolchain: `rustup doc --std` opens its local docs (add `--path` to print where they are); its source is under `$(rustc --print sysroot)/lib/rustlib/src/rust/library/` once the `rust-src` component is installed.
6. **rust-analyzer**: hover, go-to-definition and diagnostics on the code you just wrote. Claude Code gets it from the `rust-analyzer-lsp` plugin; Antigravity from the `rust-analyzer` MCP server. If that server reports no workspace, call `rust_analyzer_set_workspace` with the repository root.

## Adding or upgrading a dependency

1. Run `cargo info <crate>` to see the latest version, its `rust-version`, its features and its licence.
2. Check the licence against ADR-0008 before going further.
3. Add it with `cargo add <crate>` (plus `--features` as needed) inside the crate that uses it. Edition 2024 resolves versions against the workspace `rust-version`, so `cargo add` picks a release this toolchain can build. Type no version number by hand. When a second crate needs the same dependency, move it to `[workspace.dependencies]`.
4. When upgrading, read the dependency's CHANGELOG between the locked and the new version before changing code.
5. Run `cargo deny check` and `cargo check --workspace --all-targets`.

## Done when

Every external API your change relies on was confirmed at the locked version by one of the sources above, and `cargo check --workspace --all-targets` and `cargo clippy --workspace --all-targets -- -D warnings` pass. When a source disagrees with your memory, the source wins. When two sources disagree, the locked crate's own source wins.
