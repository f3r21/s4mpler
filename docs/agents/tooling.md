# Agent tooling: Claude Code and Antigravity

The repository carries everything both tools need, so a fresh clone plus `scripts/setup-agent-tools.sh` gives any agent the same instructions, skills and documentation sources.

## Where each tool looks

| What | Claude Code | Antigravity |
|---|---|---|
| Project instructions | `AGENTS.md` (read natively from v2.1.277 when no `CLAUDE.md` exists) | `AGENTS.md` (always-on rule) |
| Skills | `.claude/skills/`, a symlink to `.agents/skills/` | `.agents/skills/` |
| MCP servers | `.mcp.json`, created from `config/claude/mcp.json` by the setup script (asks once before starting project servers) | `.agents/mcp_config.json` |
| Rust code intelligence | `rust-analyzer-lsp` plugin, enabled in `.claude/settings.json` (created from `config/claude/settings.json`) | `rust-analyzer` MCP server |
| Rust crate docs | `rust-docs` MCP server (docsrs-mcp) | same |

Keep one source of truth per thing: instructions only in `AGENTS.md` (no `CLAUDE.md`, which would make Claude Code ignore `AGENTS.md`), skills only in `.agents/skills/`. If an older Claude Code doesn't load `AGENTS.md`, create a local, untracked `CLAUDE.local.md` containing `@AGENTS.md`.

## Keeping agents from inventing Rust

1. **Verify, don't remember.** The `rust-ground-truth` skill orders the sources: `Cargo.lock`, the locked crate's source, the docs MCP at the locked version, docs.rs at that version, the toolchain's std docs, rust-analyzer.
2. **Versions come from tools.** Dependencies enter only through `cargo add`; edition 2024's resolver picks releases compatible with the workspace `rust-version`. Nobody types a version number.
3. **The compiler judges.** `cargo check`, clippy with warnings denied, and tests at the ADR-0010 seams run before any ticket is done, and again in CI.
4. **Guidelines are local.** Microsoft's Pragmatic Rust Guidelines are vendored in `docs/vendor/rust-guidelines/`, applied through the `rust-guidelines` skill, below the repository's own ADRs.
5. **Toolchain is pinned.** `rust-toolchain.toml` (created in M0) fixes the compiler and its components, so std docs and std source match what builds.

## Setup on a new Mac

1. Install rustup, then run `scripts/setup-agent-tools.sh`. It adds the Rust components, installs the two MCP servers and cargo-deny, creates `.mcp.json` and `.claude/settings.json` from `config/claude/` when they're missing, links `.claude/skills`, and installs the Claude Code plugin. Commit the two created files after the first run; from then on `config/claude/` and the committed files must stay identical, and the script warns when they don't.
2. Open the folder in Claude Code and approve the project MCP server when asked; open it in Antigravity and trust the workspace.
3. Permissions (which commands agents may run without asking) are personal: set them in your own Claude Code and Antigravity settings. The repository does not ship any.

## Known limits

- If installing `rust-analyzer-lsp` says the plugin or the marketplace `claude-plugins-official` is not found, that Mac has not registered Anthropic's official marketplace: run `claude plugin marketplace add anthropics/claude-plugins-official`, then install again. The setup script does this itself.
- `docsrs-mcp` and `rust-analyzer-mcp` each have one maintainer. If either breaks, agents fall back to the local sources in `rust-ground-truth`; remove the server from both MCP files rather than patching around it.
- `docsrs-mcp` reads `Cargo.lock` from its working directory, which a client may not set to the repository; that's why the skill always passes `version` explicitly.
- Antigravity's workspace hooks (`.agents/hooks.json`) have been reported not to fire in the IDE, so the repository uses no hooks; CI is the enforcement point.
- Antigravity shares a 20,000-token budget between skills, workflows and MCP tools; keep `.agents/skills/` to what the workflow needs.

## Updating vendored material

`scripts/sync-vendored.sh guidelines` refreshes the Rust guidelines; `scripts/sync-vendored.sh skills <commit>` refreshes the vendored skills listed in `.agents/skills/VENDORED.md`. Review the diff in a PR like any code change.
