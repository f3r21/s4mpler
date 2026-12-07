#!/usr/bin/env bash
# Claude review spec (M0-AC-18): fetch the spec of a pull request before Claude runs,
# so the Spec axis does not depend on Claude fetching issues itself.
#   scripts/claude-review-spec.sh <pr-number> <spec-file>
# Writes to <spec-file> the end of the review's prompt: between <spec> and </spec>, the
# title and body of every issue of $GH_REPO that the pull request closes, and of the
# spec issue each one is part of: its sub-issue parent, otherwise the issue its
# `Part of #n` or `Follow-up to #n` line names. Issue bodies only, never comments.
# Then a last line: "Spec fetch failed: ..." naming the issues that could not be
# fetched and why, or "No spec available: ..." when the pull request closes no issue.
# Prints step outputs for $GITHUB_OUTPUT on stdout: `issues`, the numbers of the
# fetched issues, space-separated; `not_fetched`, the issues that could not be fetched
# and why. Exits 1 with an `error` output when the closing references cannot be read.
# Needs GH_TOKEN (issues: read, pull-requests: read) and GH_REPO (owner/name).
set -euo pipefail

pr="${1:?usage: $0 <pr-number> <spec-file>}"
spec="${2:?usage: $0 <pr-number> <spec-file>}"
repo="${GH_REPO:?GH_REPO must name the repository, owner/name}"

spec_issues="$(mktemp "${TMPDIR:-/tmp}/claude-review-spec.XXXXXX")"
err="$(mktemp "${TMPDIR:-/tmp}/claude-review-spec.XXXXXX")"
trap 'rm -f "$spec_issues" "$err"' EXIT
fetched=" "
not_fetched=""
parent=""

# The last line gh wrote to stderr, as the reason of a failed call; replays all of
# that stderr to the log.
reason() {
  local line
  line="$(grep -v '^[[:space:]]*$' "$err" | tail -n 1 || true)"
  cat "$err" >&2
  echo "${line:-unknown error}"
}

# Append issue $1 to the spec as role $2 (ticket or parent), once; set `parent` to
# the issue it is part of: its sub-issue parent in this repository, else the first
# `Part of #n` or `Follow-up to #n` line of its body.
fetch() {
  local issue
  parent=""
  case "$fetched" in *" $1 "*) return 0 ;; esac
  # A deleted or transferred issue leaves the rest of the spec usable, and the review
  # names it as not fetched.
  if ! issue="$(gh api "repos/$repo/issues/$1" 2>"$err")"; then
    not_fetched+="${not_fetched:+, }#$1 ($2, $(reason))"
    echo "::warning::Could not fetch issue #$1 for the review's spec." >&2
    return 0
  fi
  fetched+="$1 "
  jq -r --arg role "$2" \
    '"<issue number=\"\(.number)\" role=\"\($role)\">\n# #\(.number): \(.title)\n\n\(.body // "")\n</issue>\n"' \
    <<<"$issue" >>"$spec_issues"
  parent="$(jq -r --arg api "/repos/$repo/issues/" '
    ((.parent_issue_url // "") | capture("\($api)(?<n>[0-9]+)$")? | .n)
    // ((.body // "") | capture("(?m)^\\s*(Part of|Follow-up to) #(?<n>[0-9]+)")? | .n)
    // empty' <<<"$issue")"
}

# Closing references can name issues of other repositories; keep this one's only.
if ! closed="$(gh pr view "$pr" --repo "$repo" --json closingIssuesReferences --jq \
  ".closingIssuesReferences[] | select(.repository.owner.login + \"/\" + .repository.name == \"$repo\") | .number" \
  2>"$err")"; then
  error="Could not read the issues that pull request #$pr closes: $(reason)"
  echo "::error::$error" >&2
  echo "error=$error"
  exit 1
fi

# Tickets first, so a closed issue that is also another ticket's parent keeps its
# ticket role.
parents=""
for number in $closed; do
  fetch "$number" ticket
  parents+="$parent "
done
for number in $parents; do fetch "$number" parent; done

{
  if [ -s "$spec_issues" ]; then printf '<spec>\n'; cat "$spec_issues"; printf '</spec>\n'; fi
  if [ -n "$not_fetched" ]; then
    printf 'Spec fetch failed: these issues could not be fetched: %s.\n' "$not_fetched"
  elif [ ! -s "$spec_issues" ]; then
    printf 'No spec available: the pull request closes no issue of %s.\n' "$repo"
  fi
} >"$spec"

fetched="${fetched# }"
echo "issues=${fetched% }"
echo "not_fetched=$not_fetched"
