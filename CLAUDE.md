@AGENTS.md

# Claude Code only

`AGENTS.md` above is the single source of the project's instructions. This file holds only what is specific to Claude Code.

## Hooks

`.claude/settings.json` (a copy of `config/claude/settings.json`) runs two hooks on every Edit, MultiEdit and Write:

- `.claude/hooks/block-unsafe.sh` refuses an edit that adds `unsafe` to a Rust file outside the places `CONTRIBUTING.md` allows. When it fires, write the code without `unsafe`, or stop and raise a `needs-decision` issue (`docs/agents/issue-tracker.md`); never route the change through a shell command to get past it.
- `.claude/hooks/rustfmt-edited.sh` formats the Rust file you just wrote, so its text can differ from what you typed.

Both need `jq`. They don't see files written by shell commands, so CI stays the enforcement point: `cargo fmt --check` for the format, and the compiler for `unsafe` (the `unsafe_code` lint). The exception is `s4mpler-app`, where a new `#[allow(unsafe_code)]` compiles: there only the hook and the CI review stop it.

## Files Claude Code protects

Claude Code protects `.claude/`, `.agents/skills/` (through the `.claude/skills` link) and `.mcp.json`. Change them only with the Edit and Write tools: never with a shell command, and never by another route around the block. Deleting a file there, or changing its mode, is the maintainer's: finish the rest of the work, then give the exact command in your `needs-decision` issue or pull request body.

## /code-review before every pull request

Run Claude Code's built-in `/code-review` on the branch before `land-ticket` opens the PR:

- `/code-review high` when the diff touches `crates/s4mpler-engine` or any code reachable from the audio callback (ADR-0005).
- `/code-review medium` for everything else.

It hunts correctness bugs and, from `medium` up, broken rules of this file and `AGENTS.md`. Spec and `CONTRIBUTING.md` conformance are checked by `ticket-review` in CI, so there is no need to run that one locally too.

## Dispatcher

The dispatcher keeps tickets moving without the maintainer (ADR-0014). It is one background session that runs a `dispatch` pass every 20 minutes; start it from the repository folder:

```
claude --bg --name dispatcher "/loop 20m /dispatch"
```

Each pass reads GitHub, triages new tickets with `agent-triage`, and launches the `ticket-implementer` subagent (`.claude/agents/`) on each ticket it starts, in the background and in its own worktree. `/dispatch --dry-run` shows what a pass would do; `claude agents` lists the sessions, and `claude stop <id>` stops the dispatcher. A background subagent asks its permission prompts in the dispatcher's session, so the dispatcher runs unattended only as far as your own permissions let a ticket's commands run without a prompt.

**Fallback: one session per ticket.** If background subagents cannot finish `land-ticket`, step 3 of `dispatch` launches each ticket as its own background session instead of a subagent, after labelling it `in-progress`; Claude Code moves the session into its own worktree:

```
claude --bg --name ticket-<N> --agent ticket-implementer "<N>"
```

## /goal for tickets with a checkable end

For a ticket whose acceptance criteria are tests, set the finish line with `/goal` instead of re-prompting. The evaluator only reads the conversation and runs nothing, so the condition asks for the output to be shown. For example:

```
/goal The tests m2_ac_14 and m2_ac_15 pass and `cargo clippy --all-targets -- -D warnings` is clean, both shown in their full output in the last turn; or, after 3 attempts at the same failure, the blocker is explained
```

`/goal` shows progress; `/goal clear` cancels it.
