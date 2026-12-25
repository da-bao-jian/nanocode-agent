# Requirements

Stages: Requested → Implemented → Tested → Deployed → Verified.

## Verify skill

Harry, 25 December 2026: add a `verify` skill so an agent can test a change to `swarm` end to end in an orb.

- Done when: `.claude/skills/verify/SKILL.md` is on `amp-orb`, and each of its steps has run as written in an orb.
- Stage: Tested. Every command block ran in an orb on 25 December 2026.
- Not covered: Codex workers (a run can refresh the shared ChatGPT login) and the macOS sandbox (an orb is Linux).

## Found while testing, not requested

Harry decides whether to fix these.

- `swarmctl.py watch` never returns when the run ended before it started and the tmux session is still open.
- `swarm resume <run-id>` with no prompt on a `done` run overwrites its report with an empty one.
- `swarm run` exits 0 when the run fails, for example on a rejected token.
