#!/usr/bin/env bash
# Claude review verdict (M0-AC-18, M0-AC-19): turn the review's findings into the
# body of one pull-request review and the result of the `claude-review` check.
#   scripts/claude-review-verdict.sh <result-file> <body-file>
# <result-file> is the JSON result of `claude -p --output-format json` (missing or
# empty if Claude Code did not run); its `structured_output` holds the findings.
# REVIEW_ISSUES, if set, lists the issues the review was given as its spec, and
# REVIEW_NOT_FETCHED those that could not be fetched and why; the log shows them next
# to the turns and the permission denials of the run.
# SPEC_OUTCOME `failure` means the spec could not be fetched, so the review did not
# run; SPEC_ERROR says why and RUN_URL links the run.
# Exit 0: pass (no blocking finding, or the API credit is exhausted);
# exit 1: blocking findings; exit 2: the review did not run.
# In GitHub Actions it also sets the step output `outcome`: ok, blocking,
# credit_error, spec_failed or failed.
set -euo pipefail

outcome() {
  if [ -n "${GITHUB_OUTPUT:-}" ]; then echo "outcome=$1" >>"$GITHUB_OUTPUT"; fi
}

result="${1:?usage: $0 <result-file> <body-file>}"
body="${2:?usage: $0 <result-file> <body-file>}"

if [ "${SPEC_OUTCOME:-}" = failure ]; then
  why="${SPEC_ERROR:-The fetch step failed; see its log.}"
  printf '## Claude review\n\nThe Claude review did not run: the spec could not be fetched. %s\n\nRun: %s\n' \
    "$why" "${RUN_URL:-the claude-review workflow log}" >"$body"
  outcome spec_failed
  echo "::error::The Claude review did not run (outcome spec_failed): the spec could not be fetched. $why"
  exit 2
fi

output=""
if [ -s "$result" ]; then
  echo "Claude Code ended with:"
  jq -c --arg issues "${REVIEW_ISSUES:-}" --arg not_fetched "${REVIEW_NOT_FETCHED:-}" \
    '{subtype, is_error, num_turns,
          issues: (if $issues != "" then $issues
                   elif $not_fetched != "" then "none"
                   else "none (no spec available)" end),
          not_fetched: (if $not_fetched == "" then "none" else $not_fetched end),
          permission_denials: (.permission_denials // [] | length),
          denied: [.permission_denials[]? | .tool_input.command // .tool_name],
          total_cost_usd, api_error_status,
          result: (if .structured_output then null else .result end)}' "$result" || true
  output="$(jq -c '.structured_output // empty' "$result" 2>/dev/null || true)"
fi

if [ -n "$output" ]; then
  jq -r --arg not_fetched "${REVIEW_NOT_FETCHED:-}" '
    def item: "- **\(.title)**"
      + (if .location then " (`\(.location)`)" else "" end)
      + (if .axis then " [\(.axis)]" else "" end)
      + ": \(.detail)";
    ([.findings[] | select(.blocking)]) as $blocking
    | ([.findings[] | select(.blocking | not)]) as $other
    | "## Claude review\n\n\(.summary)\n"
      + (if $not_fetched != "" then "\n**Spec fetch failed:** these issues could not be fetched: \($not_fetched).\n" else "" end)
      + (if ($blocking | length) > 0 then "\n### Blocking\n\n" + ($blocking | map(item) | join("\n")) + "\n" else "" end)
      + (if ($other | length) > 0 then "\n### Other findings\n\n" + ($other | map(item) | join("\n")) + "\n" else "" end)
      + "\nBlocking findings fail the `claude-review` check; other findings are comments."
  ' <<<"$output" >"$body"
  blocking="$(jq '[.findings[] | select(.blocking)] | length' <<<"$output")"
  if [ "$blocking" -gt 0 ]; then
    outcome blocking
    echo "::error::The Claude review reported $blocking blocking finding(s)."
    exit 1
  fi
  outcome ok
  echo "The Claude review reported no blocking finding."
  exit 0
fi

# The API refuses with a billing error when the credit is exhausted; Claude Code
# repeats the API's text ("Your credit balance is too low ...") in the result.
if [ -s "$result" ] && jq -e '
    .is_error == true
    and ((.result // "") | test("credit balance is too low"; "i"))
  ' "$result" >/dev/null 2>&1; then
  notice="The Claude review was skipped: the monthly API credit is exhausted. The check passes so that merging is not blocked."
  printf '## Claude review\n\n%s\n' "$notice" >"$body"
  outcome credit_error
  echo "::notice::$notice"
  exit 0
fi

printf '## Claude review\n\nThe Claude review could not run; see the `claude-review` workflow log.\n' >"$body"
outcome failed
echo "::error::The Claude review could not run."
exit 2
