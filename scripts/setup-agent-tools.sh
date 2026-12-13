#!/usr/bin/env bash
# One-time setup of the agent tooling on a developer Mac. Safe to re-run.
set -euo pipefail
root="$(git rev-parse --show-toplevel 2>/dev/null || (cd "$(dirname "$0")/.." && pwd))"
cd "$root"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing $1: $2" >&2; exit 1; }; }
need rustup "install it from https://rustup.rs"
need cargo "it comes with rustup"

echo "== Rust components (rust-analyzer, std source, clippy, rustfmt)"
rustup component add rust-analyzer rust-src clippy rustfmt

echo "== MCP servers and checks used by agents"
cargo install --locked docsrs-mcp
cargo install --locked rust-analyzer-mcp
cargo install --locked cargo-deny

echo "== Claude Code: project config, skills link and rust-analyzer plugin"
mkdir -p .claude
# The tracked templates in config/claude/ become Claude Code's project files.
for pair in "config/claude/mcp.json:.mcp.json" "config/claude/settings.json:.claude/settings.json"; do
  src="${pair%%:*}"; dst="${pair##*:}"
  if [ -e "$dst" ]; then
    cmp -s "$src" "$dst" || echo "$dst differs from $src; review it by hand"
  else
    cp "$src" "$dst" && echo "created $dst from $src"
  fi
done
if [ -L .claude/skills ]; then
  echo ".claude/skills already links to $(readlink .claude/skills)"
elif [ -e .claude/skills ]; then
  echo ".claude/skills exists and is not a symlink; move its contents to .agents/skills and rerun" >&2
  exit 1
else
  ln -s ../.agents/skills .claude/skills
fi
if command -v claude >/dev/null 2>&1; then
  # A stale local copy of the official marketplace makes the install fail with "not found".
  claude plugin marketplace update claude-plugins-official >/dev/null 2>&1 \
    || claude plugin marketplace add anthropics/claude-plugins-official >/dev/null 2>&1 || true
  claude plugin install rust-analyzer-lsp@claude-plugins-official --scope project \
    || echo "Inside Claude Code, run: /plugin install rust-analyzer-lsp@claude-plugins-official"
else
  echo "Claude Code not found; skipping the plugin."
fi

command -v gh >/dev/null 2>&1 || echo "GitHub CLI not found; install it with: brew install gh"
command -v jq >/dev/null 2>&1 || echo "jq not found; the Claude Code hooks need it (edits stay blocked without it): brew install jq"

echo "== Installed agent tools"
cargo install --list | grep -E '^(docsrs-mcp|rust-analyzer-mcp|cargo-deny) ' || true
