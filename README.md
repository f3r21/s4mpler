# s4mpler

An open-source sampler and beat-making app for macOS (Apple Silicon, macOS 14.6+), in the spirit of the SP-404 and Koala Sampler. Written in Rust, built mostly by coding agents.

Status: specified, not yet implemented. Start with `docs/specs/v1-overview.md`; agents start with `AGENTS.md`.

## Working on s4mpler with agents

The repository is self-contained for Claude Code and Antigravity: instructions in `AGENTS.md`, skills in `.agents/skills/`, MCP servers in `.agents/mcp_config.json` (Antigravity) and `config/claude/` (Claude Code, installed by the setup script), and a vendored copy of the Rust guidelines the agents follow. On a new Mac:

```sh
# rustup from https://rustup.rs first, then:
scripts/setup-agent-tools.sh
```

Details and known limits: `docs/agents/tooling.md`.

## Licence

Licensed under either of MIT or Apache-2.0, at your option. Vendored material keeps its own licence: `.agents/skills/LICENSE-mattpocock-skills` and `docs/vendor/rust-guidelines/LICENSE` (both MIT).
