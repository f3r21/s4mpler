#!/usr/bin/env bash
# Claude review spec (M0-AC-18): fetch the spec of a pull request before Claude runs,
# so the Spec axis does not depend on Claude fetching issues itself.
#   scripts/claude-review-spec.sh <pr-number> <spec-file>
# Writes to <spec-file> the title and body of every issue of $GH_REPO that the pull
# request closes, and of the spec issue each one is part of: its sub-issue parent,
# otherwise the issue its `Part of #n` or `Follow-up to #n` line names. Issue bodies
# only, never comments. <spec-file> stays empty when the pull request closes no issue.
# Prints the numbers of the fetched issues, space-separated, on stdout.
# Needs GH_TOKEN (issues: read, pull-requests: read) and GH_REPO (owner/name).
set -euo pipefail

pr="${1:?usage: $0 <pr-number> <spec-file>}"
spec="${2:?usage: $0 <pr-number> <spec-file>}"
repo="${GH_REPO:?GH_REPO must name the repository, owner/name}"

: >"$spec"
fetched=" "
parent=""

# Append issue $1 to the spec file as role $2 (ticket or parent), once; set `parent`
# to the issue it is part of: its sub-issue parent in this repository, else the
# first `Part of #n` or `Follow-up to #n` line of its body.
fetch() {
  local issue
  parent=""
  case "$fetched" in *" $1 "*) return 0 ;; esac
  # A deleted or transferred issue leaves the rest of the spec usable.
  if ! issue="$(gh api "repos/$repo/issues/$1")"; then
    echo "::warning::Could not fetch issue #$1 for the review's spec." >&2
    return 0
  fi
  fetched+="$1 "
  jq -r --arg role "$2" \
    '"<issue number=\"\(.number)\" role=\"\($role)\">\n# #\(.number): \(.title)\n\n\(.body // "")\n</issue>\n"' \
    <<<"$issue" >>"$spec"
  parent="$(jq -r --arg api "/repos/$repo/issues/" '
    ((.parent_issue_url // "") | capture("\($api)(?<n>[0-9]+)$")? | .n)
    // ((.body // "") | capture("(?m)^\\s*(Part of|Follow-up to) #(?<n>[0-9]+)")? | .n)
    // empty' <<<"$issue")"
}

# Closing references can name issues of other repositories; keep this one's only.
closed="$(gh pr view "$pr" --repo "$repo" --json closingIssuesReferences --jq \
  ".closingIssuesReferences[] | select(.repository.owner.login + \"/\" + .repository.name == \"$repo\") | .number")"

# Tickets first, so a closed issue that is also another ticket's parent keeps its
# ticket role.
parents=""
for number in $closed; do
  fetch "$number" ticket
  parents+="$parent "
done
for number in $parents; do fetch "$number" parent; done

fetched="${fetched# }"
echo "${fetched% }"
