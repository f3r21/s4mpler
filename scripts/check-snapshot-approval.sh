#!/usr/bin/env bash
# Snapshot gate (ADR-0011, M0-AC-13): fail when a PR adds, changes or removes files
# under any `snapshots/` directory and lacks the `snapshots-approved` label.
#   scripts/check-snapshot-approval.sh <base-sha> <head-sha>
# SNAPSHOTS_APPROVED=true means the PR carries the label.
set -euo pipefail

base="${1:?usage: $0 <base-sha> <head-sha>}"
head="${2:?usage: $0 <base-sha> <head-sha>}"

changed="$(git diff --name-only "$base...$head" | grep -E '(^|/)snapshots/' || true)"

if [ -z "$changed" ]; then
  echo "No snapshot files changed."
  exit 0
fi

if [ "${SNAPSHOTS_APPROVED:-false}" = "true" ]; then
  echo "Snapshot files changed; the PR carries snapshots-approved:"
  echo "$changed"
  exit 0
fi

echo "::error::Snapshot files changed without the snapshots-approved label:"
echo "$changed"
echo "The maintainer approves the new images by adding the snapshots-approved label."
exit 1
