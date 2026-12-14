---
name: after-merge
description: Bring the local clone back to a clean master after a pull request merged. Use right after a merge, or when the user says "clean up" or "back to master".
---

# After a merge

Run each command on its own, in order. `<branch>` is the branch that just merged.

1. `git switch master`
2. `git pull --ff-only`
   If it refuses, local `master` has commits of its own: stop and show `git log origin/master..master --oneline` to the maintainer.
3. `git fetch --prune`
4. `git branch -d <branch>`
   Lowercase `-d` refuses a branch that is not merged. If it refuses, stop and say so.
5. `git worktree list`
   If a worktree still holds the branch, Claude Code's sandbox cannot remove it; give the maintainer the command from `docs/agents/tooling.md`, Known limits.

Done when `git status` shows `master` up to date with `origin/master` and nothing to commit, and `git log -1 --oneline` is the merge commit of the pull request.
