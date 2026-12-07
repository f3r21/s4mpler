#!/usr/bin/env bash
# Refresh vendored agent material, then review the diff before committing.
#   scripts/sync-vendored.sh guidelines
#   scripts/sync-vendored.sh skills <commit-sha>
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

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
    sed -n 's/^- `skills\/\([^`]*\)`$/\1/p' .agents/skills/VENDORED.md | while read -r path; do
      name="$(basename "$path")"
      rm -rf ".agents/skills/$name"
      cp -R "$tmp/skills/skills/$path" ".agents/skills/$name"
    done
    cp "$tmp/skills/LICENSE" .agents/skills/LICENSE-mattpocock-skills
    echo "Now set the commit in .agents/skills/VENDORED.md to $sha."
    ;;
  *)
    echo "usage: $0 guidelines | skills <commit-sha>" >&2
    exit 2
    ;;
esac
