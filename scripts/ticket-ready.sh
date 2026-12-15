#!/usr/bin/env bash
# Ticket ready (ADR-0014): fail a pull request when an issue it closes is not ready.
#   scripts/ticket-ready.sh <pr-number> <base-sha> <head-sha>
# Each issue of $GH_REPO that the pull request closes must
#   - be labelled `ready-for-agent` and not `needs-decision`;
#   - have no open blocker (GitHub's issue dependencies);
#   - meet the Definition of Ready of docs/agents/issue-tracker.md: a `Touches:` line;
#     acceptance criteria, the `- [ ]` items of its body, at least one; for a spec ticket,
#     each with an ID such as `M3-AC-07` and naming its seam (`seam 1` to `seam 5`,
#     ADR-0010); and, for a UI ticket (its `Touches:` line names `s4mpler-ui` or a View),
#     screens in `design/screens/m<n>/` for its milestone: that of its first `M<n>-AC-` ID
#     for a spec ticket, the one its `Milestone: M<n>` line names for any other.
#     A spec ticket is one whose parent is a `Spec:` issue: its GitHub parent issue or,
#     failing that, the issue named by a `Part of #<n>` line at the top of its body.
# A pull request that closes no issue passes only if it changes nothing outside
# `docs/specs/` and `design/screens/`.
# Needs GH_TOKEN (issues: read, pull-requests: read) and GH_REPO (owner/name).
set -euo pipefail

pr="${1:?usage: $0 <pr-number> <base-sha> <head-sha>}"
base="${2:?usage: $0 <pr-number> <base-sha> <head-sha>}"
head="${3:?usage: $0 <pr-number> <base-sha> <head-sha>}"
repo="${GH_REPO:?GH_REPO must name the repository, owner/name}"

# Closing references can name issues of other repositories; keep this one's only.
closed="$(gh pr view "$pr" --repo "$repo" --json closingIssuesReferences --jq \
  ".closingIssuesReferences[] | select(.repository.owner.login + \"/\" + .repository.name == \"$repo\") | .number")"

if [ -z "$closed" ]; then
  others="$(git diff --name-only "$base...$head" | grep -v -E '^(docs/specs|design/screens)/' || true)"
  if [ -z "$others" ]; then
    echo "The pull request closes no issue and changes only specs and screens."
    exit 0
  fi
  echo "::error::The pull request closes no issue. Add \`Closes #<n>\` for its ticket to the body; only a change to docs/specs/ or design/screens/ alone needs none. It changes:"
  echo "$others"
  exit 1
fi

problems=""
problem() { problems+="- #$1 $2"$'\n'; }

for number in $closed; do
  issue="$(gh api "repos/$repo/issues/$number")"
  labels="$(jq -r '[.labels[].name] | join(" ")' <<<"$issue")"
  case " $labels " in *" ready-for-agent "*) ;; *) problem "$number" "is not labelled ready-for-agent." ;; esac
  case " $labels " in *" needs-decision "*) problem "$number" "is labelled needs-decision: the maintainer has not decided yet." ;; esac
  blockers="$(jq -r '.issue_dependencies_summary.blocked_by // 0' <<<"$issue")"
  if [ "$blockers" != 0 ]; then problem "$number" "has $blockers open blocker(s)."; fi

  body="$(jq -r '.body // ""' <<<"$issue" | tr -d '\r')"
  touches="$(grep -m 1 -E '^[[:space:]]*[*_]*Touches[*_]*:' <<<"$body" || true)"
  if [ -z "$touches" ]; then problem "$number" "has no \`Touches:\` line naming the crates and views it changes."; fi
  criteria="$(grep -E '^[-*] \[[ xX]\] ' <<<"$body" || true)"
  parent="$(jq -r '.parent_issue_url // ""' <<<"$issue")"
  parent="${parent#https://api.github.com/}"
  if [ -z "$parent" ]; then
    part_of="$(grep -m 1 -v -E '^[[:space:]]*$' <<<"$body" | grep -o -E '^[[:space:]]*Part of #[0-9]+' | tr -dc '0-9' || true)"
    if [ -n "$part_of" ]; then parent="repos/$repo/issues/$part_of"; fi
  fi
  spec=""
  if [ -n "$parent" ]; then
    if ! parent_title="$(gh api "$parent" --jq '.title')"; then
      problem "$number" "names a parent issue that cannot be read: ${parent#repos/}."
    fi
    case "$parent_title" in Spec:*) spec=yes ;; esac
  fi
  if [ -z "$criteria" ]; then
    problem "$number" "has no acceptance criteria: no \`- [ ]\` items in its body."
  elif [ -n "$spec" ]; then
    no_id="$(grep -c -v -E '\bM[0-9]+-AC-[0-9]+\b' <<<"$criteria" || true)"
    no_seam="$(grep -c -v -i -E '\bseam [1-5]\b' <<<"$criteria" || true)"
    if [ "$no_id" != 0 ]; then problem "$number" "has $no_id acceptance criteria without an ID such as \`M3-AC-07\`."; fi
    if [ "$no_seam" != 0 ]; then problem "$number" "has $no_seam acceptance criteria that name no seam (\`seam 1\` to \`seam 5\`, ADR-0010)."; fi
  fi
  if grep -q -E 's4mpler-ui|[[:alpha:]] View\b' <<<"$touches"; then
    if [ -n "$spec" ]; then
      milestone="$(grep -o -m 1 -E '\bM[0-9]+-AC-' <<<"$body" | head -n 1 | tr -dc '0-9' || true)"
      without="without an \`M<n>-AC-\` ID"
    else
      milestone="$(grep -m 1 -E '^[[:space:]]*[*_]*Milestone[*_]*:' <<<"$body" \
        | grep -o -m 1 -E '\bM[0-9]+\b' | head -n 1 | tr -dc '0-9' || true)"
      without="outside a spec without a \`Milestone: M<n>\` line"
    fi
    if [ -z "$milestone" ]; then
      problem "$number" "is a UI ticket $without, so its screens cannot be found."
    elif [ -z "$(git ls-tree --name-only "$head" "design/screens/m$milestone/" | grep -E '\.png$' || true)" ]; then
      problem "$number" "is a UI ticket, and design/screens/m$milestone/ holds no approved screen."
    fi
  fi
done

if [ -z "$problems" ]; then
  echo "Every issue the pull request closes is ready: #${closed//$'\n'/, #}."
  exit 0
fi
echo "::error::An issue the pull request closes is not ready (Definition of Ready, docs/agents/issue-tracker.md):"
printf '%s' "$problems"
echo "Triage the ticket and update its body, or raise a needs-decision issue; then edit the pull request to run this check again."
exit 1
