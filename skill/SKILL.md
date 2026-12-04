---
name: swarm
description: Start, watch, steer, stop, resume and review `swarm` runs (the nanocode swarm runner in ~/dev/nanocode-agent; Claude Fable coordinates, Codex Astra workers do the work, one git worktree and branch per run). A code run builds, refactors or optimizes. A document run fact-checks a text, reviews and revises writing, researches a question into a sourced report, or reviews a design document over several rounds. Use when the user types /swarm, asks to start, check on, steer, stop, resume or review a swarm run, or asks for a swarm to fact-check, audit, review, research or polish a document or a design.
argument-hint: "[repo] <goal> [--max-minutes N] [--max-cost N] [swarm run flags] | status | steer <message> | stop | review | resume <run-id> [prompt]"
---

# /swarm

You ride the swarm for the user. You start the run, watch it, pass on their steering, and
review the result. In a code run, the coordinator (Fable) plans and commits, and the workers
(Astra) write the code. In a document run the roles turn around: the coordinator edits the
text, and the workers research and review it. Do not edit files in the run's worktree
yourself while it runs.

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
6. Watch it with `CTL watch <run-id>`. It prints one line per notable event and exits with
   `run ended` when the run stops. It continues from the end of the log if restarted.
   - **Claude Code:** start a Monitor on it with `timeout_ms` 1800000 and description
     `swarm <run-id>`. If the Monitor expires while the run still goes, start it again.
   - **Amp:** start it as a background shell command, then keep checking its new output
     with the shell status tool (waits of up to 60 s) until it prints `run ended`. If the
     watch process ends early, start it again.
   - **In an Amp orb** (`$AMP_CURRENT_THREAD_ID` is set and the OS is Linux), do not end
     your turn while the run goes. An orb pauses 5 minutes after the agent stops working,
     and a pause kills the run. Keep watching until `run ended`, relaying events as you go.
7. Tell the user the run ID, branch and limits. Tell them they can watch live with
   `tmux attach -t swarm-<run-id>` (in an orb, from the thread's Terminal tab), and leave
   with Ctrl-B then D.

## Document runs (writing, research, design documents)

A document run starts like any other run, with a document recipe or `--doc`. The workers
review the text, one lens each (sources, numbers, argument, style, format), and write
findings; the coordinator revises the text and has the revision checked again, for at most
3 rounds. Every claim gets a row in a claim ledger, and it counts as checked only when a
worker reopened its source and quoted the passage.

| The user asks to | Start with |
|---|---|
| check the facts, figures, data or quotations of a text | `--recipe fact-check "<path>"` |
| review, audit or polish an essay, post, report or doc | `--recipe writing-review "<path>"` |
| research a question and write it up | `--recipe research "<question>"` |
| review, audit or finalize a design or spec | `--recipe design-review "<path>"` |
| anything else about a document | `--doc "<goal in their words>"` |

- The text after the recipe may go on after the path. Add what the coordinator cannot find:
  who reads the document, which parts are fixed (the owner's own wording, approved
  sections), and which decisions belong to the owner. Name the repo's writing guide when
  there is one (for example `web/skills/writing/SKILL.md` in chip-in); its rules then
  override the defaults.
- The document must be committed. A run starts from the last commit, so an uncommitted or
  untracked document is not in its worktree. Check with `git status --short -- <path>`,
  and ask the user whether to commit it first.
- `fact-check`, `writing-review` and `research` turn web search on. `design-review` and
  `--doc` do not; add `--web` when the document cites web pages.
- The value of the review is that the workers are a different model family from the
  coordinator. If the run starts with the note that workers run on `claude:opus`, tell the
  user the review is less independent, and why (no Codex login).
- The working files are in `~/.swarm/runs/<run-id>/review/`: `claims.md` (the ledger),
  `decisions.md` (rejected findings and decisions left to the owner), and
  `round-<n>/<lens>.md` (each worker's findings). They are not committed.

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

### Reviewing a document run

Do this instead of steps 3 and 4:

1. Read `review/claims.md` and `review/decisions.md`, and the full diff of the document.
2. Check the coordinator's work yourself. Reopen the source of every figure the run changed
   and of at least five other claims marked supported, and compare the quoted passage. Run
   the repo's checks for the document in the worktree.
3. Report: what changed and why; the ledger counts by verdict; every claim still not
   supported; the findings the coordinator rejected that you would accept; the decisions
   left to the owner, each with its options; and the check results. Say which claims you
   reopened yourself.
4. In an Amp orb, publish `claims.md` and `decisions.md` as an artifact, because the review
   folder goes away with the orb.
5. Do not merge, publish or deploy the text. The owner reads the revision first.

## Resume

`CTL start resume <run-id> ["<next goal>"]`, then watch again. With no prompt it rejoins the
last turn; use that after a stop or crash. With a prompt it gives the same run its next goal.

## Logins

`swarm` takes long-lived tokens first, then the machine's CLI logins:

- Claude: `CLAUDE_CODE_OAUTH_TOKEN` (from `claude setup-token`), then the Claude Code login,
  then `ANTHROPIC_API_KEY`.
- Codex: `OPENAI_API_KEY`, then `CODEX_ACCESS_TOKEN` (a ChatGPT access token, `at-...`), then
  `~/.nanocode/auth.json`, then the Codex CLI login.

A ChatGPT plan login reaches an orb as the Amp secret `CODEX_AUTH_JSON`, the content of a
`~/.codex/auth.json`. `swarm run` and `swarm resume` write it to `~/.codex/auth.json` when
that file is missing or older, so `codex:astra` workers work there.

That login refreshes about every 10 days, and a refresh replaces the token. So in an orb,
when a run ends, compare `last_refresh` in `~/.codex/auth.json` with the one in
`$CODEX_AUTH_JSON` (print only that field, never the file). If the file's is later, store
the file back: manage_amp, topic `secrets`, operation `set`, scope `personal`, name
`CODEX_AUTH_JSON`, `value_file` the path of `~/.codex/auth.json`. Without this the next orb
starts with a used token and Codex workers fail with an auth error; the fix then is a new
`codex login` on the user's computer and storing its file again.

With no Codex login at all, `swarm run` moves the default `codex:astra` workers to
`claude:opus` and says so. In an Amp orb only these secrets exist. If a run fails with an auth
error there, tell the user which secret is missing. Never print token values.

## Rules

- Never add `--no-sandbox` unless the user asks. On Linux there is no Seatbelt sandbox; the
  run says so and the machine (an orb) is the boundary.
- In an orb, the run's worktree lives inside the orb. Push its branch when the user wants
  to keep the result, because a deleted orb keeps only the main checkout's Git changes.
- Never put secrets in a goal or steer message.
- In repos that handle real money or other high-risk code, keep tests and CI. Do not follow
  the article's "delete tests" advice.
- Never send text to a swarm tmux pane except through `CTL send`. It checks that the run is
  live first.
