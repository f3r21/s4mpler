#!/usr/bin/env bash
# Snapshot gate (ADR-0011, ADR-0014, M0-AC-13): fail when a PR adds, changes or removes
#   - files under any `snapshots/` directory without the `snapshots-approved` label;
#   - files under `design/screens/` without the `design-approved` label;
# or when the label it needs was added by anyone but the maintainer.
#   scripts/check-snapshot-approval.sh <base-sha> <head-sha>
# Who added a label comes from the PR's timeline: its last `labeled` or `unlabeled`
# event for that label. Needs GH_TOKEN (issues: read, pull-requests: read), GH_REPO
# (owner/name), PR_NUMBER and MAINTAINER, the maintainer's GitHub login.
set -euo pipefail

base="${1:?usage: $0 <base-sha> <head-sha>}"
head="${2:?usage: $0 <base-sha> <head-sha>}"
maintainer="${MAINTAINER:?MAINTAINER must name the GitHub login of the maintainer}"

changed="$(git diff --name-only "$base...$head")"

# The login of whoever added label $1 last, empty if the PR does not carry it.
labelled_by() {
  local last
  last="$(gh api --paginate "repos/$GH_REPO/issues/$PR_NUMBER/timeline" --jq \
    ".[] | select((.event == \"labeled\" or .event == \"unlabeled\") and .label.name == \"$1\")
      | \"\(.event) \(.actor.login)\"" | tail -n 1)"
  case "$last" in labeled\ *) echo "${last#labeled }" ;; esac
}

# Gate $3 (the files that changed under it) on label $1; $2 names those files.
gate() {
  local label="$1" what="$2" files="$3" by
  if [ -z "$files" ]; then
    echo "No $what changed."
    return 0
  fi
  by="$(labelled_by "$label")"
  if [ "$by" = "$maintainer" ]; then
    echo "The $what changed; the maintainer added $label:"
    echo "$files"
    return 0
  fi
  if [ -z "$by" ]; then
    echo "::error::The $what changed without the $label label:"
  else
    echo "::error::The $what changed, and $label was added by $by, not by the maintainer ($maintainer):"
  fi
  echo "$files"
  echo "Only the maintainer approves them, by adding the $label label."
  return 1
}

status=0
gate snapshots-approved "snapshot files" "$(grep -E '(^|/)snapshots/' <<<"$changed" || true)" || status=1
gate design-approved "screens under design/screens/" "$(grep -E '^design/screens/' <<<"$changed" || true)" || status=1
exit "$status"
