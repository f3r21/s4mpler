#!/usr/bin/env bash
# Claude Code PreToolUse hook (Edit, MultiEdit, Write): refuses an edit that adds
# `unsafe` code to a Rust file outside the places CONTRIBUTING.md allows.
# Exit 2 blocks the edit and hands stderr back to Claude.
# Keep ALLOWED in step with the `unsafe` rule in CONTRIBUTING.md.
set -euo pipefail

if ! command -v jq >/dev/null 2>&1; then
  echo "block-unsafe hook: jq is missing (brew install jq). Edits are refused until it is installed, so the unsafe rule is never skipped silently." >&2
  exit 2
fi

input="$(cat)"
file="$(jq -r '.tool_input.file_path // empty' <<<"$input")"
case "$file" in
  *.rs) ;;
  *) exit 0 ;;
esac

root="${CLAUDE_PROJECT_DIR:-$(pwd)}"
rel="${file#"$root"/}"

ALLOWED=(
  'crates/s4mpler-stretch/*'                                # the stretch crate (FFI)
  'spikes/s4mpler-stretch/*'                                # its spike
  'crates/s4mpler-app/src/termination.rs'                   # macOS termination module
  'crates/s4mpler-app/src/audio.rs'                         # audio-device glue
  'crates/s4mpler-app/tests/support/simulated_device.rs'    # audio-device glue for tests
)
for pattern in "${ALLOWED[@]}"; do
  # shellcheck disable=SC2053 # the pattern is a glob on purpose
  [[ "$rel" == $pattern ]] && exit 0
done

# Only the text the edit writes counts: new_string (Edit), content (Write), edits[].new_string (MultiEdit).
added="$(jq -r '.tool_input | [.new_string, .content, (.edits // [] | .[].new_string)] | map(select(. != null)) | join("\n")' <<<"$input")"

# unsafe blocks, fns, impls, traits, extern blocks, unsafe attributes, and lints that switch the check off.
if grep -Eq '(^|[^[:alnum:]_])unsafe[[:space:]]*(\{|\(|fn([^[:alnum:]_]|$)|impl([^[:alnum:]_]|$)|trait([^[:alnum:]_]|$)|extern([^[:alnum:]_]|$))|allow\([^)]*unsafe_code' <<<"$added"; then
  cat >&2 <<MSG
Blocked: this edit adds \`unsafe\` code to $rel.
CONTRIBUTING.md allows \`unsafe\` only in the s4mpler-stretch crate, in audio-device glue
and in crates/s4mpler-app/src/termination.rs. Write it without \`unsafe\`, or stop and ask
the maintainer whether this file should join the list (CONTRIBUTING.md and this hook).
MSG
  exit 2
fi
exit 0
