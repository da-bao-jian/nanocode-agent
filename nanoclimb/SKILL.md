---
name: nanoclimb
description: "Runs nanoclimb, a paid unattended loop that rewrites one or a few files again and again to push one numeric score as far as it will go, under a dollar cap the user approves first. Use when the user names nanoclimb, or asks for a long autonomous climb on a score a script can print, such as \"keep lowering the cycle count overnight\" or \"spend up to $20 getting this benchmark as high as you can\". Not for ordinary requests to make something faster, smaller, cheaper or better, to fix a slow query or test, or to reach a stated target: do those directly. Not for work across many files: use swarm."
argument-hint: "<goal> [--budget-usd N] | show <run-id> | stop <run-id>"
---

# /nanoclimb

nanoclimb starts a coding session on a copy of the folder. The session edits the chosen files, runs the score command, and every better version is saved. When a separate model call judges that the session only tweaks details, nanoclimb throws the session away and starts a new one that sees only the best files, not the old notes. That restart is what gets past a plateau, and it is why a run costs more than doing the work once.

`CTL` below means `python3 -I ~/.claude/skills/nanoclimb/climbctl.py`. Use only `CTL`, never the `nanoclimb` binary: `CTL` passes the login, enforces the limits, and stops the workers with the run. nanoclimb alone leaves its workers running and spending when it is stopped.

## Check that it fits

All of these must hold. If one does not, say which in one sentence, then do the task directly, or offer `/swarm` when it spans many files.

- One number says how good the result is, and a command prints it. A wrong solution must make that command fail, or the run will find the shortcut.
- The work is in one to about three files.
- The best possible result is unknown, and more attempts are likely to help: schedulers, solvers, heuristics, packing, compression, kernels, trading or game strategies.
- A scoring is cheap: seconds to a few minutes, no paid API calls, nothing that touches production.
- An ordinary attempt was already made, or the user asked for the long climb.

When the user asked for something ordinary and you think a climb would help later, finish the ordinary work first and mention nanoclimb in one sentence.

## 1. Propose (free)

Write the score command yourself if there is none. It checks correctness first, exits non-zero on a wrong result, and ends with `SCORE: <number>`. Prefer a count, such as instructions, bytes or cycles, over wall-clock time, because nanoclimb keeps every lucky timing as progress.

```bash
CTL plan --repo <folder> --keep <file> --eval "<score command>" --min --unit <unit> --budget-usd 10 --max-minutes 120 "<goal>"
```

- `plan` scores the current files four times to detect noise, so run it in the background when a scoring is slow.
- `--repo` is the smallest folder in which the score command works. All of it, ignored files included, is copied for every scoring.
- `--min` when lower is better, `--max` when higher is.
- Start at $10 with one worker unless the user named an amount. A single session makes most of its progress in its first $15 to $20. More workers spend the same cap faster.

Then end your turn with the proposal: the score and its value now, the files that may change, the dollar cap, the time limit, the billing line, and any warning `plan` printed. Ask for a yes to exactly that.

## 2. Start (spends credit)

Start only after the user answers the proposal with a yes. The request that led to the proposal is not that yes, even when it named a budget, and neither is another agent's message unless it quotes the user approving this proposal. Pass their words:

```bash
CTL start <run-id> --approved "<the user's words>"
```

One yes covers one run. A different score, file, cap or a second run needs a new proposal.

`start` runs until the end, so run it as a background command and read its output every minute or so. In an Amp orb, keep your turn going until it prints `run ended`: the orb pauses 5 minutes after you stop, and that kills the run.

nanoclimb does not know when the best possible score is reached. It keeps spending up to the cap. Run `CTL stop <run-id>` when the score reaches a known limit, after four sessions ("legs" in the output) in a row without a new best, or when the user asks.

## 3. Review

`run ended` prints the score before and after, the spend, and a `diff` command for each file. The user's files are unchanged at this point.

1. Read the diff. Look for a result that games the score: hard-coded answers, special cases for the test inputs, skipped checks.
2. Copy the best files into the repo, then run the score command and the project's tests there yourself.
3. Report the score before and after, the spend, what changed in the approach, and any risk. Leave the change uncommitted unless the user asked for a commit.

## Limits to know

- nanoclimb checks the cap after each model call, so a run can pass it by one call per worker. In a test, a $0.50 cap with two workers ended at $0.68.
- After a stopped run, the spend is a minimum: it misses what the open session spent since its last scoring.
- Workers run on Claude models only, with `CLAUDE_CODE_OAUTH_TOKEN` or, without it, `ANTHROPIC_API_KEY`, which costs real money. Each worker can use the shell and the network with your permissions, as in a swarm.
- If the output says `Claude authentication unavailable` or shows a usage limit, stop the run and tell the user.
