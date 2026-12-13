#!/usr/bin/env bash
# Refresh vendored agent material, then review the diff before committing.
#   scripts/sync-vendored.sh guidelines
#   scripts/sync-vendored.sh skills <commit-sha>
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

# Vendored skills whose upstream name collides with a Claude Code built-in, and
# the name they get here (see .agents/skills/VENDORED.md). Every vendored skill
# that names it in backticks or quotes is rewritten to the new name.
rename_vendored_skills() {
  local from="code-review" to="ticket-review"
  rm -rf ".agents/skills/$to"
  mv ".agents/skills/$from" ".agents/skills/$to"
  sed -i '' "s/^name: $from\$/name: $to/" ".agents/skills/$to/SKILL.md"
  sed -n 's/^- `skills\/\([^`]*\)`.*$/\1/p' .agents/skills/VENDORED.md | while read -r path; do
    name="$(basename "$path")"
    [ "$name" = "$from" ] && name="$to"
    { grep -rlE "[\`\"]$from[\`\"]" ".agents/skills/$name" || true; } | while read -r f; do
      sed -i '' -E "s/([\`\"])$from([\`\"])/\1$to\2/g" "$f"
    done
  done
}

case "${1:-}" in
  guidelines)
    curl -fsSL https://microsoft.github.io/rust-guidelines/agents/all.txt \
      -o docs/vendor/rust-guidelines/all.txt
    shasum -a 256 docs/vendor/rust-guidelines/all.txt
    echo "Now update the dates and SHA-256 in docs/vendor/rust-guidelines/SOURCE.md."
    ;;
  skills)
    sha="${2:?usage: $0 skills <commit-sha>}"
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    git clone --quiet https://github.com/mattpocock/skills "$tmp/skills"
    git -C "$tmp/skills" checkout --quiet "$sha"
    sed -n 's/^- `skills\/\([^`]*\)`.*$/\1/p' .agents/skills/VENDORED.md | while read -r path; do
      name="$(basename "$path")"
      rm -rf ".agents/skills/$name"
      cp -R "$tmp/skills/skills/$path" ".agents/skills/$name"
    done
    cp "$tmp/skills/LICENSE" .agents/skills/LICENSE-mattpocock-skills
    rename_vendored_skills
    echo "Now set the commit in .agents/skills/VENDORED.md to $sha."
    ;;
  *)
    echo "usage: $0 guidelines | skills <commit-sha>" >&2
    exit 2
    ;;
esac
