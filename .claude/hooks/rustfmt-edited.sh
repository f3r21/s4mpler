#!/usr/bin/env bash
# Claude Code PostToolUse hook (Edit, MultiEdit, Write): formats the Rust file that
# was just written, the way `cargo fmt` would. A file that does not parse yet is
# left alone; `cargo xtask ci` and CI still check formatting.
set -uo pipefail

command -v jq >/dev/null 2>&1 || exit 0
file="$(jq -r '.tool_input.file_path // empty')"
case "$file" in
  *.rs) ;;
  *) exit 0 ;;
esac
root="${CLAUDE_PROJECT_DIR:-$(pwd)}"
case "$file" in
  "$root"/*) ;;
  *) exit 0 ;;
esac
[ -f "$file" ] || exit 0

# Every crate here is edition 2024; cargo fmt passes the same flag.
rustfmt --edition 2024 "$file" >/dev/null 2>&1 || true
exit 0
