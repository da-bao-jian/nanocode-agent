# swarm

Ride a coding swarm on any git repo, in the style of
[Effective Swarm Riding for Engineers](https://www.paradigm.xyz/writing/swarms).
Built on [nanocode](https://nanocode.xyz).

- **Claude coordinates.** By default Fable 5.2 measures, splits the goal, reviews diffs, reruns
  checks and commits.
- **Codex builds.** By default Astra 6.2 workers write the code, several at the same time, each
  on its own files.
- **Your checkout stays untouched.** Each run gets its own git worktree and branch
  `swarm/<run-id>`. You review and merge.
- **Sandboxed.** The whole process tree runs under macOS Seatbelt (see below).
- **Durable.** Every turn, tool call and worker is journaled. Stop or crash, then `swarm resume`.
- **Steerable.** Type a message while it runs to redirect the coordinator.

## Install

Needs macOS, [Rust](https://rustup.rs), tmux (`brew install tmux`), and Claude Code and the
Codex CLI, both signed in.

```bash
git clone https://github.com/da-bao-jian/nanocode-agent ~/dev/nanocode-agent
~/dev/nanocode-agent/install.sh   # installs `swarm` to ~/.cargo/bin and /swarm to ~/.claude/skills/swarm
```

To update, run `git pull` and then `./install.sh` again.

Logins: it uses your existing Claude Code login and your Codex CLI login (`~/.codex/auth.json`),
so nothing else is needed. `ANTHROPIC_API_KEY` or `OPENAI_API_KEY` override them. For big swarms,
API keys avoid plan rate limits.

## Use

```bash
# Say the goal like the article says: ambitious and measurable
swarm run --repo ~/dev/app "Make the order matcher in src/matcher.rs 10x faster"

# Or use a recipe from the article (see `swarm recipes`)
swarm run --repo ~/dev/app --recipe dst "the settlement engine in src/settle"
swarm run --repo ~/dev/app --recipe difftest "our parser against the reference in vendor/ref"

# Documents: workers review and research, the coordinator edits the text
swarm run --repo ~/dev/site --recipe fact-check "content/essay.md"
swarm run --repo ~/dev/site --recipe writing-review "content/essay.md. Follow docs/style.md"
swarm run --repo ~/dev/app --recipe design-review "docs/design/pool.md"
swarm run --repo ~/dev/notes --recipe research "How do GPU rental marketplaces price idle capacity?"
swarm run --repo ~/dev/site --doc "Tighten docs/faq.md to half its length without losing a fact"

# Leave it for the night, with guard rails
swarm run --repo ~/dev/app --max-cost 40 --max-minutes 480 "Differentially test X against Y and close all gaps"

# While it runs: type to steer, /status for the worker table and cost, /stop or Ctrl-C to pause
swarm runs                                   # list runs
swarm resume <run-id>                        # continue a stopped or crashed run
swarm resume <run-id> "Now cover the cancel path too"   # next turn on the same session
```

Then review and merge like any branch:

```bash
cd ~/dev/app && git log --oneline main..swarm/<run-id> && git merge swarm/<run-id>
git worktree remove .claude/worktrees/swarm-<run-id>
```

### From Claude Code: `/swarm`

```text
/swarm ~/dev/app "Make the order matcher in src/matcher.rs 10x faster" --max-minutes 120
```

Claude Code starts the run in tmux session `swarm-<run-id>`, watches its log, and tells you
when workers start and finish. Ask it to steer, show status or stop. When the run ends, it
reviews the branch and runs the tests before it recommends a merge. To watch live yourself,
run `tmux attach -t swarm-<run-id>` (Ctrl-B then D to leave it running).

The skill is `skill/SKILL.md`, and its helper is `skill/swarmctl.py`
(`start`, `watch`, `send`, `stop`, `list`). Run `./install.sh` after a change to copy them to
`~/.claude/skills/swarm/`.

### In Amp orbs (cloud, from any device)

`swarm` also runs on Linux, so it can live in [Amp orbs](https://ampcode.com/docs/orbs): start
`/swarm` from a thread on your laptop or phone, and the run keeps going in the cloud.

1. Make long-lived tokens. They never refresh, so orbs can share them without logging out
   your Mac or each other:
   - Claude: `claude setup-token` (valid for a year).
   - ChatGPT, Business or Enterprise: a Codex access token (`at-...`), stored as
     `CODEX_ACCESS_TOKEN`.
   - ChatGPT, Plus or Pro: there is no such token. Make a second login that only orbs use,
     so your own stays signed in: `CODEX_HOME=/some/private/dir codex login`, then store
     that directory's `auth.json` as the secret `CODEX_AUTH_JSON`. `swarm` writes it to
     `~/.codex/auth.json` in the orb. It refreshes about every 10 days and each refresh
     replaces the token, so the skill stores the refreshed file back after a run. Two orbs
     that refresh at the same moment can still log each other out; log in again then.
   - With neither, orb runs use Claude workers (`claude:opus`) automatically.
2. Store them as personal Amp secrets (Settings -> Secrets & Env Vars):
   `CLAUDE_CODE_OAUTH_TOKEN`, and `CODEX_ACCESS_TOKEN` or `CODEX_AUTH_JSON`.
3. In each project that should run swarms, set the **Pre-setup Script** (Project Settings ->
   Orb) to:
   ```bash
   curl -fsSL https://raw.githubusercontent.com/da-bao-jian/nanocode-agent/amp-orb/orb/setup.sh | sh
   ```
   It installs tmux, Rust, `swarm` and the skill. Amp snapshots the orb, so the build runs once.
4. In a thread in that project: `/swarm make the test suite run under 30s --max-minutes 90`.

Notes:

- There is no Seatbelt on Linux; the orb itself is the sandbox.
- An orb pauses 5 minutes after the agent stops working, which would kill the run. The skill
  tells the agent to keep watching until the run ends, so keep the thread's turn going.
- Orb time is billed while the run goes; model use comes from your Claude and ChatGPT plans.
- Push the `swarm/<run-id>` branch to keep the result; orbs are deleted after 7 idle days.

### Limits on a Claude or ChatGPT plan

On a plan you are not billed per token, so `--max-cost` is a usage meter: the dollars the run
would cost on the API. The plan's own limits (Claude's 5-hour and weekly windows, the Codex
plan limits) still apply.

- Use `--max-minutes` as the main limit.
- Use `--max` (fewer workers) and `--thinking medium` to use the plan more slowly.
- Check what is left with `/usage` in Claude Code and `/status` in the Codex CLI.
- When Claude rate-limits, nanocode waits for the `retry-after` time and tries again. When a
  Codex worker reaches its plan limit, the worker can fail. Stop the run, and resume it after
  the window resets.

### Options

| Option | Default | Meaning |
|---|---|---|
| `--coordinator` | `claude:fable` | Coordinator as `harness:model` (`claude:opus`, `codex:sol`, ...) |
| `--worker` | `codex:astra` | Worker model; repeat to offer several, first is the default |
| `--max` | `6` | Most workers running at the same time |
| `--thinking` | `high` | Reasoning effort: `low` to `max` |
| `--base` | `HEAD` | Branch point of the run's worktree |
| `--in-place` | off | Work in the current checkout instead of a worktree |
| `--web` | off | Turn on web search |
| `--doc` | off | A document run: workers research and review, the coordinator edits the text. The document recipes turn it on, and `fact-check`, `writing-review` and `research` also turn on `--web` |
| `--max-cost` | none | USD limit per drive. At the limit the coordinator is told to wrap up; at 1.25× the run stops (resumable) |
| `--max-minutes` | none | Time limit per drive, same rules as `--max-cost` |
| `--allow-write` | | Extra folder the sandbox may write (repeatable) |
| `--deny-read` | | Extra folder the sandbox may not read (repeatable) |
| `--no-sandbox` | off | Run with your full permissions |

## nanoclimb: climb one score

[nanoclimb](https://github.com/paradigmxyz/nanoclimb) pushes one number as far as it will go. It
improves one or a few files against a script that prints a score, and when progress stalls it
starts a new session that sees only the best files so far. Use it for problems with no known
best answer (schedulers, solvers, packing, strategies). Use `swarm` for work across many files.

An agent loads the skill when the problem fits, however the request is worded: a script scores
each attempt cheaply and rejects wrong answers, nobody knows the best answer, and many designs are
worth trying. It makes one ordinary attempt, then proposes a run for the rest. It does not load for
work with a cause to find, such as a slow page or query, or for a target one change reaches.

```text
improve the auction solver so it clears bigger rounds within maxSearchNodes      proposes a run
optimize pack.py as much as you can                                              proposes a run
the /v1/models endpoint is slow, speed it up                                     ordinary work
/nanoclimb keep lowering the cycle count in schedule.py, up to $10               asks for a run directly
```

The skill (`nanoclimb/SKILL.md`) runs `nanoclimb/climbctl.py`, not nanoclimb itself:

- `plan` is free. It scores the current files four times and prints a proposal: the score, the
  files that may change, the dollar cap (default $10) and the time limit (default 120 minutes).
- `start` needs `--approved` with the user's words. One yes covers one run.
- `stop`, the time limit and a killed launcher all end the workers too. nanoclimb alone leaves
  them running, and forgets the open session's best result and spend.
- Results stay in `~/.nanoclimb/runs/<id>/` until someone reviews the diff and copies the files.

Workers run on Claude only. On a Claude plan the dollars measure usage at API prices; with
`ANTHROPIC_API_KEY` alone they are real charges.

`nanoclimb/install.sh` installs it. `orb/setup.sh` runs that in orbs, with prebuilt binaries. On a
Mac, run it by hand; it compiles both tools (not tested yet). Runs need `CLAUDE_CODE_OAUTH_TOKEN`,
which Claude Code hides from the commands it runs; Amp does not. The script installs its own
`nanocode` in `~/.nanoclimb/bin`, because nanoclimb needs a newer revision than the one `swarm` is
built on. To update, change both revisions and checksums in that script together and upload the
nanoclimb binary (`cargo build --release --locked --target x86_64-unknown-linux-musl`, then `xz`)
to the `orb` release under the name the script expects.

## Sandbox

nanocode's shell runs commands with your user permissions, and workers run unattended. So
`swarm` re-runs itself under `/usr/bin/sandbox-exec` (`src/sandbox.rs`). The profile of each run
is saved as `~/.swarm/runs/<id>/sandbox.sb`.

- **Writes:** nothing in your home folder except the run's worktree, the repo's `.git`,
  `~/.nanocode`, the Codex login file, build caches (cargo, npm, pnpm, bun, foundry, ...), and
  `--allow-write` paths.
- **No reads or writes:** `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.config/env`, `~/.config/gcloud`,
  `~/.config/vastai`, `~/.config/gh`, `~/.docker`, `~/.kube`, `~/.foundry/keystores`, browser
  profiles, `~/.netrc`, `~/.npmrc`, and `--deny-read` paths.
- **Network:** open, because the models are remote. A worker can still reach the internet.

## Files

- `~/.swarm/runs/<id>/run.json`: run settings and session ID
- `~/.swarm/runs/<id>/events.jsonl`: coordinator events, worker spawns, tool calls, completions
- `~/.swarm/runs/<id>/report-<turn>.md`: worker table, git summary, coordinator report
- `~/.nanocode/sessions.jsonl`: nanocode's journal, used by `resume`

## How it is built

| File | Role |
|---|---|
| `src/main.rs` | CLI; also serves as `psh`, the shell of every agent command |
| `src/drive.rs` | Runtime, coordinator, live tree view, steering, report |
| `src/coordinator.rs` | The coordinator's standing instructions, for code runs and for document runs |
| `src/recipes.rs` | Goal templates: the article's code recipes, and document recipes |
| `src/sandbox.rs` | Seatbelt profile and re-exec |
| `src/git.rs` | Worktree and branch per run |
| `src/store.rs` | Run records |

Notes from building it:

- nanocode runs on its own executor (`nanocode-executor`), not Tokio. The docs'
  `#[tokio::main]` example fails with `TokioRuntimeUnavailable`.
- The host binary must make psh its shell (`nanocode_psh::serve_if_requested`,
  `nanocode_home::shell::choose`, `nanocode_psh_embedded::embed`), or every command fails with
  `this host has not made psh its shell`.
- The coordinator can end a turn while workers still run; nanocode starts a new coordinator
  turn when their results arrive. So a drive ends only when the coordinator is idle and no
  worker is active, not when the first turn returns.
- Passing `.tools(...)` replaces Claude's default Bash/Read/Edit/Write. Use
  `nanocode::hand::tools_with(dir, HandFiles::Confined)` to keep them.
