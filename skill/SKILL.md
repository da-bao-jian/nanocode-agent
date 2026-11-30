---
name: swarm
description: Start, watch, steer, stop, resume and review `swarm` runs (the nanocode swarm runner in ~/dev/nanocode-agent; Claude Fable coordinates, Codex Astra workers write the code, one git worktree and branch per run). Use when the user types /swarm or asks to start, check on, steer, stop, resume or review a swarm run.
argument-hint: "[repo] <goal> [--max-minutes N] [--max-cost N] [swarm run flags] | status | steer <message> | stop | review | resume <run-id> [prompt]"
---

# /swarm

You ride the swarm for the user. You start the run, watch it, pass on their steering, and
review the result. Inside the run, the coordinator (Fable) plans and commits, and the workers
(Astra) write the code. Do not edit files in the run's worktree yourself while it runs.

`CTL` below means `python3 -I ~/.claude/skills/swarm/swarmctl.py`. Run `CTL --help` for usage
and `swarm run --help` for run flags.

## Start (when the arguments hold a goal)

1. Read the arguments: repo path (default: the current project's git root), goal, and any
   `swarm run` flags. If there is no goal, ask for one.
2. Run `git -C <repo> status --short`. The run starts from the last commit, so uncommitted
   changes are not included. If there are any, tell the user and ask whether to start anyway.
   Do not commit for them unless they ask.
3. Limits. Assume the user signs in with Claude and ChatGPT plans, not API keys:
   - If neither `--max-minutes` nor `--max-cost` is given, add `--max-minutes 120` and say so.
   - `--max-cost` counts API-equivalent dollars from token use. It is a usage meter, not money
     charged.
   - Fewer workers (`--max 3`) and `--thinking medium` use the plan more slowly.
4. If the goal has no number to check (a speed, a count, a list of cases), suggest a measurable
   version in one line. Start with the user's words unless they change them.
5. Start it. Pass the goal through a quoted heredoc, so quotes in it are safe:
   ```bash
   GOAL=$(cat <<'GOAL_EOF'
   <goal text>
   GOAL_EOF
   )
   python3 -I ~/.claude/skills/swarm/swarmctl.py start run --repo <repo> --max-minutes 120 "$GOAL"
   ```
   It prints the run ID, branch, worktree, limits and tmux session `swarm-<run-id>`.
6. Start a Monitor on `CTL watch <run-id>` with `timeout_ms` 1800000 and description
   `swarm <run-id>`. If the Monitor expires while the run still goes, start it again. It
   continues from the end of the log.
7. Tell the user the run ID, branch and limits. Tell them they can watch live with
   `tmux attach -t swarm-<run-id>`, and leave with Ctrl-B then D.

## While it runs

- Relay events in one short line each: workers that start or finish, coordinator progress,
  failures and limit warnings. Do not relay every tool call.
- Steer when the user asks to change direction: `CTL send <run-id> "<message>"`.
- Status: `CTL send <run-id> /status`.
- Stop: `CTL stop <run-id>`. This is a clean stop, and the run can be resumed.
- With no run ID given, `CTL list` shows live sessions. Use the newest live one.
- If workers or the coordinator fail with rate-limit or usage-limit errors, the plan window is
  used up. Tell the user. Offer to stop now and resume after the window resets.

## When it ends: review

The Monitor prints `run ended`. Then do this:

1. Read the report it names (`~/.swarm/runs/<run-id>/report-<n>.md`).
2. Get `worktree`, `base` and `branch` from `~/.swarm/runs/<run-id>/run.json`. Run
   `git log --oneline <base>..<branch>` and `git diff --stat <base>..<branch>`. Read the diff
   of risky files.
3. Run the project's tests in the worktree yourself. Repeat the coordinator's before and after
   measurement there.
4. Report what changed, the before and after numbers you checked, the test results, the
   risks, and a merge recommendation. Give the merge commands. Do not merge, push or delete
   anything unless the user asks.

## Resume

`CTL start resume <run-id> ["<next goal>"]`, then watch again. With no prompt it rejoins the
last turn; use that after a stop or crash. With a prompt it gives the same run its next goal.

## Rules

- Never add `--no-sandbox` unless the user asks.
- Never put secrets in a goal or steer message.
- In repos that handle real money or other high-risk code, keep tests and CI. Do not follow
  the article's "delete tests" advice.
- Never send text to a swarm tmux pane except through `CTL send`. It checks that the run is
  live first.
