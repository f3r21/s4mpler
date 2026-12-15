# Agent tooling: Claude Code and Antigravity

The repository carries everything both tools need, so a fresh clone plus `scripts/setup-agent-tools.sh` gives any agent the same instructions, skills and documentation sources.

## Where each tool looks

| What | Claude Code | Antigravity |
|---|---|---|
| Project instructions | `CLAUDE.md`, which imports `AGENTS.md` with `@AGENTS.md` and adds only Claude Code specifics | `AGENTS.md` (always-on rule) |
| Skills | `.claude/skills/`, a symlink to `.agents/skills/` | `.agents/skills/` |
| MCP servers | `.mcp.json`, created from `config/claude/mcp.json` by the setup script (asks once before starting project servers) | `.agents/mcp_config.json` |
| Subagents | `.claude/agents/`: `ticket-implementer`, which the `dispatch` skill launches (`CLAUDE.md`, Dispatcher) | none |
| Hooks | `.claude/settings.json`: `block-unsafe.sh` before and `rustfmt-edited.sh` after every Edit, MultiEdit and Write (scripts in `.claude/hooks/`, need `jq`) | none |
| Rust code intelligence | `rust-analyzer-lsp` plugin, enabled in `.claude/settings.json` (created from `config/claude/settings.json`) | `rust-analyzer` MCP server |
| Rust crate docs | `rust-docs` MCP server (docsrs-mcp) | same |

Keep one source of truth per thing: instructions in `AGENTS.md`, with `CLAUDE.md` importing it and holding only what other tools can't use (hooks, `/goal`); skills only in `.agents/skills/`.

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

## Claude in CI

- Pull requests are reviewed by Claude in CI (`claude-review`, ADR-0011, ticket M0-08) with the `ticket-review` skill (upstream `code-review`, renamed so it no longer hides Claude Code's built-in `/code-review`; `scripts/sync-vendored.sh` reapplies the rename).
- The workflow fetches the review's spec before Claude runs (`scripts/claude-review-spec.sh`): the issues the pull request closes and the spec issue each is part of, bodies only. They go into the prompt, so Claude needs no `gh issue` permission and the Spec axis does not depend on how many issues it chooses to read. An issue it cannot fetch is named in the review as a spec fetch failure, never as "no spec available"; if the closing references themselves cannot be read, the review is skipped and the check fails with outcome `spec_failed` and a review that says why. The diff, without `Cargo.lock`, goes into the prompt too, because Claude's Bash tool returns only a preview of any output over 30,000 characters.
- It authenticates through workload identity federation: GitHub's OIDC token is exchanged for short-lived access through a service account of the Claude Console organization linked to the Max plan, and the federation rule accepts only this repository's pull-request workflows. The rule matches on token claims (`repository_owner_id`, `repository`, `event_name` = `pull_request`, `actor_id`), not on `sub`: this repository was created after 2026-07-15, so GitHub issues immutable subjects (`repo:f3r21@31838677/s4mpler@1486894349:…`) and a name-only subject pattern would never match. GitHub also withholds OIDC tokens from `pull_request` runs of forks. No API key exists to leak. That plan's monthly API credit covers the Claude API, the Agent SDK and `claude -p`, but not interactive Claude Code; interactive sessions on the Mac keep using the plan's own limits.
- The review runs Claude Code headless (`claude -p`), not `anthropics/claude-code-action`. The action is billed as Claude Code, which the credit doesn't cover: during M0 every request it made came back "Credit balance is too low" while the credit was almost untouched.
- Auto-reload stays off in the Console, so CI can never spend beyond the monthly credit; when it runs out, the check passes with a notice until the credit renews. So that this is not missed, the workflow keeps one open `ready-for-human` issue, "claude-review is not running: credit error", commenting on it at every further credit error and closing it at the next review that runs.

## Known limits

- If installing `rust-analyzer-lsp` says the plugin or the marketplace `claude-plugins-official` is not found, that Mac has not registered Anthropic's official marketplace: run `claude plugin marketplace add anthropics/claude-plugins-official`, then install again. The setup script does this itself.
- Claude Code's sandbox keeps `gh` from reading its credentials in the macOS keychain, git from reaching GitHub, and any command from changing the skills, the hooks, `.claude/settings.json` and `.mcp.json`, so agents can't open pull requests, push, or pull a change to one of those files. Add `"sandbox": {"excludedCommands": ["gh *", "git push *", "git fetch *", "git pull *"]}` to your own `.claude/settings.local.json`. The exclusion applies only when the whole call is that one command, so agents call it without pipes, `$(...)`, `cd` or redirects, and use `--jq` instead of piping to `jq`. Excluded commands run with your full access, so also deny in your own permissions the git options that start another program (`--upload-pack`, `--receive-pack`, `--exec`), also abbreviated, because git accepts any unambiguous prefix: `Bash(git * --upl*)`, `Bash(git * --rece*)`, `Bash(git * --exec=*)` and `Bash(git push* --e*)`.
- Agents change the files Claude Code protects, `.claude/`, `.agents/skills/` (through the `.claude/skills` link) and `.mcp.json`, only with the Edit and Write tools: never with a shell command, and never by another route around the block. A deletion or a change of file mode there is the maintainer's: the agent finishes the rest and gives the exact command in its `needs-decision` issue or pull request body. Decided on 2026-12-14, after #164 could not delete a skill directory from the sandbox.
- The sandbox also blocks Metal and the advisories download, so `cargo xtask ci` and `cargo xtask bless` fail inside Claude Code. With `--sandbox`, `ci` leaves out the GPU tests, the time limits and the advisories, and `bless` the image snapshots; CI runs or renders them on the macOS runner.
- The sandbox can't write `.git/worktrees`, so the worktrees `/implement-spec` creates under `.claude/worktrees/` stay after a run. Once their branches are merged, remove them from your own terminal: `for w in .claude/worktrees/agent-*; do git worktree remove --force --force "$w"; done; git worktree prune`.
- `docsrs-mcp` and `rust-analyzer-mcp` each have one maintainer. If either breaks, agents fall back to the local sources in `rust-ground-truth`; remove the server from both MCP files rather than patching around it.
- `docsrs-mcp` reads `Cargo.lock` from its working directory, which a client may not set to the repository; that's why the skill always passes `version` explicitly.
- Antigravity's workspace hooks (`.agents/hooks.json`) have been reported not to fire in the IDE, so only Claude Code has hooks. They also miss files written by shell commands; CI stays the enforcement point.
- The compiler enforces the `unsafe` rule of `CONTRIBUTING.md`: every package of the workspace forbids `unsafe_code`, except `s4mpler-app`, which only denies it because two of its files need it. There a new `#[allow(unsafe_code)]` compiles, and only the `unsafe` hook and the CI review stop it. The hook keeps its own list of allowed paths: change it together with the rule.
- Antigravity shares a 20,000-token budget between skills, workflows and MCP tools; keep `.agents/skills/` to what the workflow needs.

## Updating vendored material

`scripts/sync-vendored.sh guidelines` refreshes the Rust guidelines; `scripts/sync-vendored.sh skills <commit>` refreshes the vendored skills listed in `.agents/skills/VENDORED.md`. Review the diff in a PR like any code change.
