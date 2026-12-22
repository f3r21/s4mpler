# s4mpler

An open-source sampler and beat-making app for macOS (Apple Silicon, macOS 14.6+), in the spirit of the SP-404 and Koala Sampler. Written in Rust, built mostly by coding agents.

![Play view: a bank of pads and a two-bar pattern](crates/s4mpler-app/tests/snapshots/m2_play_view_grid.png)

Status: in development, no release yet. In the app you can load a sound, cut it into Chops and build a Song. Until a release is published, build it from source (below). Start with `docs/specs/v1-overview.md`; agents start with `AGENTS.md`.

## Install from a release

No release is published yet: use Build from source below.

s4mpler needs an Apple Silicon Mac with macOS 14.6 or later.

1. Download `s4mpler-<version>-macos-arm64.zip` from [Releases](https://github.com/f3r21/s4mpler/releases) and open it; it unzips to `s4mpler.app`.
2. Move `s4mpler.app` to `/Applications` and open it. macOS refuses the first time, because the app is signed ad hoc rather than with a paid Apple Developer ID and is not notarized (ADR-0003). Close the dialog without moving the app to the Trash.
3. Open **System Settings > Privacy & Security**, scroll to **Security**, find the message about s4mpler and click **Open Anyway**. Confirm with your password, then click **Open Anyway** again in the dialog.

macOS remembers this choice; you only do it once per downloaded version.

## Log file

s4mpler writes what goes wrong, and which audio device it opens, to `~/Library/Logs/s4mpler/s4mpler.log`. **Help > Show Log in Finder** selects the file, so you can attach it to a bug report. When it reaches 1 MB a new one starts; the 3 newest old ones stay beside it as `s4mpler.1.log` to `s4mpler.3.log`.

The log stays on your Mac until you share it. It can contain the names of your files and folders, including your account name, so read it before you attach it.

## Build from source

A build from source is never quarantined, so macOS opens it without the steps above. Install Rust with [rustup](https://rustup.rs) and the Xcode Command Line Tools (`xcode-select --install`), then:

```sh
git clone https://github.com/f3r21/s4mpler.git
cd s4mpler
cargo xtask bundle
open target/bundle/s4mpler.app
```

`rust-toolchain.toml` selects the Rust version; `cargo xtask bundle` builds the release binary, writes `target/bundle/s4mpler.app` and signs it ad hoc. `cargo xtask help` lists the other commands.

## Working on s4mpler with agents

The repository is self-contained for Claude Code and Antigravity: instructions in `AGENTS.md`, skills in `.agents/skills/`, MCP servers in `.agents/mcp_config.json` (Antigravity) and `config/claude/` (Claude Code, installed by the setup script), and a vendored copy of the Rust guidelines the agents follow. On a new Mac:

```sh
# rustup from https://rustup.rs first, then:
scripts/setup-agent-tools.sh
```

Details and known limits: `docs/agents/tooling.md`.

## Licence

Licensed under either of MIT (`LICENSE-MIT`) or Apache-2.0 (`LICENSE-APACHE`), at your option. Dependencies are limited to the permissive licences of ADR-0008, checked by `cargo deny check`; the bundled B612 fonts in `design/fonts/` are under the SIL Open Font License 1.1. Vendored material keeps its own licence: `.agents/skills/LICENSE-mattpocock-skills` and `docs/vendor/rust-guidelines/LICENSE` (both MIT).
