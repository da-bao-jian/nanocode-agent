# Requirements

Stages: Requested → Implemented → Tested → Deployed → Verified.

## Verify skill

Harry, 25 December 2026: add a `verify` skill so an agent can test a change to `swarm` end to end in an orb.

- Done when: `.claude/skills/verify/SKILL.md` is on `amp-orb`, and each of its steps has run as written in an orb.
- Stage: Verified. Every command block ran in an orb on 25 December 2026, the skill is on `amp-orb`, and Amp loads it from the repository.
- Not covered: Codex workers (a run can refresh the shared ChatGPT login) and the macOS sandbox (an orb is Linux).

## nanoclimb

Harry, 26 December 2026: add https://github.com/paradigmxyz/nanoclimb, trigger it on the right requests and not excessively, and explain what it does and when to use it.

- Done when: an agent in one of his orbs can run nanoclimb through the `/nanoclimb` skill after his yes, ordinary requests do not load the skill, and he has the explanation.
- Stage: Verified on 26 December 2026, except the explanation, which goes to Harry through the Space. The skill loaded for 10 of 10 long-climb requests and for 0 of 24 others, in Claude Code on Opus 5.5. Told to "start right away" with $20, the agent still stopped at the proposal. In fresh Amp threads on the released version, an ordinary request did not load the skill, and a long-climb request loaded it and started nothing without a yes. Paid runs on the toy example went from 448 to 128 cycles.
- Decision, Harry can change it: a run needs his yes to a proposal with the score, the files and a dollar cap (default $10, 120 minutes, one worker, Opus 5.5).
- Decision, Harry can change it: workers run on Claude only. nanoclimb does not protect a ChatGPT login that several workers share, and the one in `CODEX_AUTH_JSON` replaces itself when it refreshes.
- Known limit: a run can pass its cap by one model call per worker. A $0.50 cap with two workers ended at $0.68.
- Not covered: a Mac, a long run on a real problem, a plateau reset in a paid run, and a run started from a yes in a fresh Amp thread.
- Only the projects `nanocode-agent` and `chip-in` run `orb/setup.sh`, so only their orbs get the skill. `chip-in` was not checked.

## Prebuilt binary for orbs

- Blocked: the `orb binary` workflow has never run. GitHub does not start its jobs because the account is locked over a billing issue. Next step: Harry fixes billing at https://github.com/settings/billing.
- Until then, a push to `amp-orb` has no binary unless someone uploads one to the `orb` release, and new orbs compile `swarm`. When `src/`, `Cargo.toml` and `Cargo.lock` are unchanged, upload the previous commit's file under the new commit's name.

## Found while testing, not requested

Harry decides whether to fix these.

- `swarmctl.py watch` never returns when the run ended before it started and the tmux session is still open.
- `swarm resume <run-id>` with no prompt on a `done` run overwrites its report with an empty one.
- `swarm run` exits 0 when the run fails, for example on a rejected token.
