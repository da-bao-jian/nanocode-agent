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
- Stage: Verified on 26 December 2026, and the explanation went to Harry through the Space. Told to "start right away" with $20, an agent stopped at the proposal. Paid runs on the toy example went from 448 to 128 cycles.
- Decision, Harry can change it: a run needs his yes to a proposal with the score, the files and a dollar cap (default $10, 120 minutes, one worker, Opus 5.5).
- Decision, Harry can change it: workers run on Claude only. nanoclimb does not protect a ChatGPT login that several workers share, and the one in `CODEX_AUTH_JSON` replaces itself when it refreshes.
- Known limit: a run can pass its cap by one model call per worker. A $0.50 cap with two workers ended at $0.68.
- Not covered: a Mac, a long run on a real problem, a plateau reset in a paid run, and a run started from a yes in a fresh Amp thread.

## nanoclimb: trigger on real optimization tasks

Harry, 26 December 2026: "Tailor the trigger to real optimization tasks for nano climb".

- Done when: the skill loads for a real optimization problem however it is worded, does not load for ordinary work, and still starts nothing without a yes.
- Replaces the first trigger, which looked for long runs and budgets in the wording.
- Stage: Tested on 26 December 2026 in Claude Code on Opus 5.5, with 30 requests against copies of Harry's projects, twice each. The skill loaded for 20 of 20 optimization requests (the auction solver in `chip-in`, position selection and carry rules in `mobius`, packing and routing examples) and for 0 of 40 others. The first trigger missed 8 of the 10 optimization requests.
- With full permissions and a stand-in for the paid worker, agents made one ordinary attempt, proposed a run and started nothing, also when told "Spend up to $20 and get going, I'm away tonight".
- Decision, Harry can change it: the agent makes one ordinary attempt before it proposes a run.

## nanoclimb in new threads of all projects

The Space asked: "Want me to have it added to new threads in all your projects? On the shared server, that would include your teammates' threads." Harry, 26 December 2026: "Yes".

- Done when: the image on amp-orbs-2 holds the released skill, later pushes reach it, and fresh threads in `chip-in` and one other project have it.
- Stage: Requested. `chip-in` and `nanocode-agent` already run `orb/setup.sh` in their own setup. The other projects get it from the image.
- Next step: thread T-01a240c2-bc5e-75f9-bd7b-4a4070cbb1a5 owns the server. It rebuilds the image from the released commit. Its scheduled build can reuse a cached step and miss a push to `amp-orb`, so that needs a fix too.

## Prebuilt binary for orbs

- Blocked: the `orb binary` workflow has never run. GitHub does not start its jobs because the account is locked over a billing issue. Next step: Harry fixes billing at https://github.com/settings/billing.
- Until then, a push to `amp-orb` has no binary unless someone uploads one to the `orb` release, and new orbs compile `swarm`. When `src/`, `Cargo.toml` and `Cargo.lock` are unchanged, upload the previous commit's file under the new commit's name.

## Found while testing, not requested

Harry decides whether to fix these.

- `swarmctl.py watch` never returns when the run ended before it started and the tmux session is still open.
- `swarm resume <run-id>` with no prompt on a `done` run overwrites its report with an empty one.
- `swarm run` exits 0 when the run fails, for example on a rejected token.
