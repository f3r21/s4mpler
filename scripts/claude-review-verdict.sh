#!/usr/bin/env bash
# Claude review verdict (M0-AC-18, M0-AC-19): turn the review's findings into the
# body of one pull-request review and the result of the `claude-review` check.
#   scripts/claude-review-verdict.sh <body-file>
# STRUCTURED_OUTPUT is the action's structured output (empty if the review failed);
# EXECUTION_FILE is the action's execution log (may be missing).
# Exit 0: pass (no blocking finding, or the API credit is exhausted);
# exit 1: blocking findings; exit 2: the review did not run.
set -euo pipefail

body="${1:?usage: $0 <body-file>}"
output="${STRUCTURED_OUTPUT:-}"
log="${EXECUTION_FILE:-}"

if [ -n "$output" ]; then
  jq -r '
    def item: "- **\(.title)**"
      + (if .location then " (`\(.location)`)" else "" end)
      + (if .axis then " [\(.axis)]" else "" end)
      + ": \(.detail)";
    ([.findings[] | select(.blocking)]) as $blocking
    | ([.findings[] | select(.blocking | not)]) as $other
    | "## Claude review\n\n\(.summary)\n"
      + (if ($blocking | length) > 0 then "\n### Blocking\n\n" + ($blocking | map(item) | join("\n")) + "\n" else "" end)
      + (if ($other | length) > 0 then "\n### Other findings\n\n" + ($other | map(item) | join("\n")) + "\n" else "" end)
      + "\nBlocking findings fail the `claude-review` check; other findings are comments."
  ' <<<"$output" >"$body"
  blocking="$(jq '[.findings[] | select(.blocking)] | length' <<<"$output")"
  if [ "$blocking" -gt 0 ]; then
    echo "::error::The Claude review reported $blocking blocking finding(s)."
    exit 1
  fi
  echo "The Claude review reported no blocking finding."
  exit 0
fi

if [ -f "$log" ]; then
  echo "Claude Code ended with:"
  jq -c '.[] | select(.type == "result" or .error) | {type, subtype, error, result}' "$log"
fi

# The API refuses with a billing error when the credit is exhausted; Claude Code
# tags the message with `billing_error` and repeats the API's text in the result.
if [ -f "$log" ] && jq -e '
    any(.[]; .error == "billing_error"
      or ((.result // "") | test("credit balance is too low"; "i")))
  ' "$log" >/dev/null; then
  notice="The Claude review was skipped: the monthly API credit is exhausted. The check passes so that merging is not blocked."
  printf '## Claude review\n\n%s\n' "$notice" >"$body"
  echo "::notice::$notice"
  exit 0
fi

printf '## Claude review\n\nThe Claude review could not run; see the `claude-review` workflow log.\n' >"$body"
echo "::error::The Claude review could not run."
exit 2
