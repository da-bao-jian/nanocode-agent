---
name: verify
description: "Check a change to swarm by building the binary in an Amp orb and driving real runs against a throwaway repo: bad input, start, steer, stop, resume, limits, documents, install. Use before shipping any change to src/, skill/swarmctl.py, install.sh or orb/setup.sh, but not for README edits alone. To start or manage a swarm on a real project, use the swarm skill instead."
user-invocable: true
---

# Verify a change to swarm

The repo has no automated tests, so this is the check. Run everything from the repo root. Each block starts with `. /tmp/swarm-verify/env.sh` because every shell call is a new shell.

Steps 1, 2 and 5 use no model credit. **Steps 3 and 4 use Harry's Claude plan** through `CLAUDE_CODE_OAUTH_TOKEN`: about $0.02 API-equivalent for all of step 3, about $0.40 for step 4.

Do steps 1 and 2 for every change. Then do the parts of 3 to 5 that the change touches, and try to break the changed behavior in ways this file does not list.

## 1. Build and isolate (free)

An orb has the released `swarm` on PATH and no Rust. Install Rust once, then build. The first build takes about 80 seconds on 16 cores, so run it in the background and poll it.

```bash
[ -x ~/.cargo/bin/cargo ] || curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path
PATH="$HOME/.cargo/bin:$PATH" CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked
```

One `unreachable statement` warning in `src/main.rs` is normal on Linux.

Then make the test area. It keeps run records, the nanocode journal, the Codex login and the tmux server away from the real ones.

```bash
rm -rf /tmp/swarm-verify && mkdir -p /tmp/swarm-verify/{codex,tmux,home} && cat > /tmp/swarm-verify/env.sh <<EOF
export SV=/tmp/swarm-verify REPO=$PWD
export SWARM_HOME=\$SV/swarm NANOCODE_HOME=\$SV/nanocode CODEX_HOME=\$SV/codex TMUX_TMPDIR=\$SV/tmux
export PATH="\$REPO/target/debug:\$PATH"
unset CODEX_AUTH_JSON TMUX
CHEAP="--coordinator claude:haiku --worker claude:haiku --max 2 --thinking low"
ctl() { python3 -I "\$REPO/skill/swarmctl.py" "\$@"; }
status() { jq -r .status "\$SWARM_HOME/runs/\$1/run.json"; }
EOF
. /tmp/swarm-verify/env.sh
git init -q $SV/demo && cd $SV/demo
printf 'def add(a, b):\n    return a - b\n' > calc.py
printf '# Calc\n\nThere are three functions in calc.py.\n' > DOC.md
cat > check.sh <<'EOF'
#!/bin/sh
# Slow on purpose, so there is time to steer and stop a run.
python3 -c 'import time; time.sleep(40)'
python3 -B -c 'from calc import add; assert add(2, 3) == 5; print("ok")'
EOF
chmod +x check.sh && git add . && git -c user.name=demo -c user.email=demo@example.com commit -qm "Demo"
command -v swarm   # must print <repo>/target/debug/swarm
```

Keep `CODEX_AUTH_JSON` unset. A run that uses it can refresh the ChatGPT login, which replaces the token every other orb shares.

## 2. Bad input (free)

None of these reaches a model.

```bash
. /tmp/swarm-verify/env.sh; cd $SV
t() { echo "--- $*"; timeout 20 "$@"; echo "exit $?"; }
t swarm runs
t swarm recipes
t swarm run --repo demo
t swarm run --repo /nope x
t swarm run --repo home x
t swarm run --repo demo --recipe nope x
t swarm run --repo demo --coordinator claude:nope x
t swarm run --repo demo --worker codex:astra --worker claude:opus x
t swarm run --repo demo --thinking huge x
t swarm run --repo demo --base nope x
t swarm resume nope
CODEX_AUTH_JSON='junk' t swarm run --repo demo --recipe nope x
CODEX_AUTH_JSON='{"tokens":{"x":"fake"},"last_refresh":"2026-01-02"}' t swarm run --repo demo --recipe nope x
stat -c '%a %n' codex/auth.json; rm codex/auth.json
ctl send nope hi; ctl start run --repo /nope x
CLAUDE_CODE_OAUTH_TOKEN=bad t swarm run --repo demo $CHEAP --max-minutes 1 "bad token" </dev/null
swarm runs; git -C demo branch
```

Expect `runs` and `recipes` to exit 0, and every other line up to the bad token to print a one-line `error:` that names the problem (clap usage errors exit 2, the rest exit 1). The fake login is written with mode 600. The bad token gives `turn failed: ... 401`, and that run is listed as `failed`. Only that run leaves a branch.

## 3. A real run (uses Claude credit, about $0.02)

Haiku keeps this cheap and tests the runner, not the quality of the work. Start a run, then steer and stop it while its worker is busy:

```bash
. /tmp/swarm-verify/env.sh
ctl start run --repo $SV/demo $CHEAP --max-minutes 10 "Spawn one worker that fixes add() in calc.py and then runs ./check.sh in the foreground. Do not run check.sh yourself. Commit the fix." | tee $SV/start.txt
ID=$(awk '/^run:/{print $2}' $SV/start.txt); echo $ID > $SV/id
for i in $(seq 25); do ctl send $ID /status | tee $SV/s.txt; grep -q '(1 running)' $SV/s.txt && break; sleep 1; done
ctl send $ID "Also give add() the docstring: Return the sum of a and b."
sleep 3; ctl stop $ID; status $ID   # stopped
```

Resume it with no prompt and watch it to the end. This takes 1 to 2 minutes; run it in the background and poll it.

```bash
. /tmp/swarm-verify/env.sh; ID=$(cat $SV/id)
ctl start resume $ID && timeout 300 python3 -I $REPO/skill/swarmctl.py watch $ID
```

The pane (`tmux capture-pane -p -t swarm-$ID`) must show the worker as `running (restored)`. Then judge the result yourself, not from the report:

```bash
. /tmp/swarm-verify/env.sh; ID=$(cat $SV/id); W=$SV/demo/.claude/worktrees/swarm-$ID
status $ID; cat $SWARM_HOME/runs/$ID/report-*.md
git -C $W status --short; git -C $W diff master -- calc.py; (cd $W && ./check.sh)
git -C $SV/demo status --short; cat $SV/demo/calc.py
```

Expect status `done`, a fix that includes the steered docstring, `ok` from `check.sh`, and a main checkout that is clean and still has the bug. Haiku sometimes leaves the fix uncommitted; that is the model, not a runner bug.

For a change to limits or document runs, also run these two. They can run at the same time.

```bash
. /tmp/swarm-verify/env.sh
ctl start run --repo $SV/demo $CHEAP --max-minutes 1 "Time limit test: spawn one worker that runs ./check.sh in the foreground five times, one call each."
ctl start run --repo $SV/demo $CHEAP --max-minutes 5 --doc "Check DOC.md against calc.py. Use one worker and one round."
```

The first sends `Limit reached` to the coordinator at 1 minute and stops at 1.25 minutes with status `stopped`, unless it wrapped up before that. The second corrects "three functions" in DOC.md on its branch and writes `review/claims.md` in its run folder.

## 4. Default models (uses Claude credit, about $0.40)

Run this only when the change touches the coordinator's instructions (`src/coordinator.rs`), `src/recipes.rs`, or model and login handling. Haiku does not follow those instructions closely enough to judge them.

```bash
. /tmp/swarm-verify/env.sh
ctl start run --repo $SV/demo --max 2 --max-minutes 10 --thinking medium "Fix the bug in add() in calc.py and add a pytest test that passes. pytest is not installed; use: uv run --no-project --with pytest pytest"
```

With no Codex login the worker moves from `codex:astra` to `claude:opus` and the pane says so. Watch it, then review it as in step 3. The fix must be committed on the run's branch.

Codex workers are not covered. If the change touches Codex code, ask Harry before a run with `CODEX_AUTH_JSON` set, and afterwards store a refreshed login back as `skill/SKILL.md` describes under Logins. Otherwise report Codex as not verified.

## 5. Install scripts (free)

For a change to `install.sh`, `orb/setup.sh` or `skill/`. The temporary home and the dummy `sudo` keep this orb's own `swarm` and `/usr/local/bin` link as they are. `orb/setup.sh` clones, so it tests only committed changes.

```bash
. /tmp/swarm-verify/env.sh; cd $REPO; sh -n install.sh && sh -n orb/setup.sh
mkdir -p $SV/shim $SV/h1 $SV/h2 $SV/h3; printf '#!/bin/sh\necho "skipped: sudo $*"\n' > $SV/shim/sudo; chmod +x $SV/shim/sudo
echo "== install.sh with a prebuilt binary"
HOME=$SV/h1 SWARM_BIN=$REPO/target/debug/swarm ./install.sh && $SV/h1/.cargo/bin/swarm --help | head -1
echo "== setup.sh, download"
HOME=$SV/h2 PATH="$SV/shim:$PATH" sh orb/setup.sh
echo "== setup.sh, compile this branch"
# HOME comes last: assignments before it still see the real home.
RUSTUP_HOME=~/.rustup CARGO_HOME=~/.cargo CARGO_INSTALL_ROOT=$SV/h3/.cargo CARGO_TARGET_DIR=$REPO/target \
  SWARM_REPO=$REPO SWARM_BRANCH=$(git branch --show-current) PATH="$SV/shim:$HOME/.cargo/bin:$PATH" HOME=$SV/h3 sh orb/setup.sh
```

Each part ends with `installed: ...`. The download part fetches the `amp-orb` commit on GitHub, so it prints `downloaded prebuilt binary`, or compiles when that commit's `orb binary` workflow has not finished.

## 6. Clean up and report

```bash
. /tmp/swarm-verify/env.sh; tmux kill-server; rm -rf /tmp/swarm-verify
```

Report what you ran, what you saw, and what you could not check. An orb cannot check the macOS sandbox (`src/sandbox.rs`): runs here print `no Seatbelt sandbox on this OS`.

## Traps

- A failed run still exits 0. Read `status` in `run.json`, not the exit code.
- `status: done` means the coordinator stopped, not that the goal was met. Check the diff.
- `watch` on a run that has already ended never returns while its tmux session is open. Start it right after `start`, and put a `timeout` on it.
- Resuming a `done` run with no prompt overwrites its report with an empty one. Give it a prompt.
- Run IDs are the UTC minute plus the first four words of the goal. The same goal twice in one minute fails with `a branch named ... already exists`.
- Agents cannot run `sleep` in the foreground, so a goal that says "sleep 45" gives no time to steer. Use `check.sh`.
- Do not end your turn while a run goes. The orb pauses 5 minutes later, and the pause kills the run.
