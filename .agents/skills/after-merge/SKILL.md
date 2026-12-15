---
name: after-merge
description: Bring the local clone back to a clean master after a pull request merged. Use right after a merge, or when the user says "clean up" or "back to master".
---

# After a merge

Run each command on its own, in order. Stop at the first one that fails and raise a `needs-decision` issue with its message (open or update one as `docs/agents/issue-tracker.md`, Needs-decision issues, says); never get past it with `-D`, `--hard`, a stash or a discard. `<branch>` is the branch that just merged. If `git status --short` prints anything before you start, stop and raise a `needs-decision` issue that lists it.

1. `git fetch --prune`
2. `git merge-base --is-ancestor <branch> origin/master`
   It prints nothing; exit 1 means the branch is not merged.
3. `git switch --detach`, then `git pull --ff-only origin master`
   Moves this clone to the merged `master`. It has to be `git pull`: `git switch` runs in Claude Code's sandbox, which cannot change the skills, the hooks, `.claude/settings.json` or `.mcp.json` (`docs/agents/tooling.md`, Known limits).
4. In the main clone: `git fetch . HEAD:master`, then `git switch master`.
   If the fetch refuses, local `master` has commits of its own or another worktree holds it.
   In a second worktree (`git rev-parse --git-dir` prints a path under `.git/worktrees/`): stay detached. Never switch it to `master`: only one worktree can hold a branch, and the main clone needs that one.
5. `git worktree list`
   If another worktree holds `<branch>`, Claude Code's sandbox cannot remove it: stop and raise a `needs-decision` issue with the command from `docs/agents/tooling.md`, Known limits.
6. `git branch -d <branch>`
   In the sandbox it prints `could not lock config file .git/config` and still deletes the branch.

Done when `git status` shows nothing to commit and `git rev-parse HEAD origin/master` prints the same commit twice. That commit need not be your pull request's: the other lane may have merged after you. If the two differ, it merged while you ran these steps: run `git pull --ff-only origin master` again.
