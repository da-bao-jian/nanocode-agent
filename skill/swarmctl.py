#!/usr/bin/env python3
"""Run `swarm` inside tmux so an agent (Claude Code or Amp) can start, watch, steer and stop it.

  swarmctl.py start run --repo ~/dev/app --max-minutes 120 "goal"
  swarmctl.py start resume <run-id> ["next goal"]
  swarmctl.py watch <run-id> [--from-start]     one line per notable event; exits when the run ends
  swarmctl.py send <run-id> "<message>"          steer; "/status" prints the status line
  swarmctl.py stop <run-id>                      clean stop, resumable
  swarmctl.py list                               live tmux sessions and recent runs

Each run lives in tmux session `swarm-<run-id>`. Attach with `tmux attach -t swarm-<run-id>`.
"""

import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

EXIT_MARK = "[swarm exited."


def runs_dir() -> Path:
    home = os.environ.get("SWARM_HOME")
    return Path(home) / "runs" if home else Path.home() / ".swarm" / "runs"


def find(name: str, fallback: str) -> str:
    path = shutil.which(name) or fallback
    if not Path(path).exists():
        sys.exit(f"error: {name} not found (looked on PATH and at {fallback})")
    return path


TMUX = find("tmux", "/opt/homebrew/bin/tmux")


def tmux(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run([TMUX, *args], capture_output=True, text=True, check=check)


def session(run_id: str) -> str:
    return f"swarm-{run_id}"


def has_session(name: str) -> bool:
    return tmux("has-session", "-t", f"={name}", check=False).returncode == 0


def pane(name: str, lines: int = 400) -> str:
    return tmux("capture-pane", "-p", "-J", "-t", name, "-S", f"-{lines}", check=False).stdout


def meta(run_id: str) -> dict:
    path = runs_dir() / run_id / "run.json"
    for _ in range(5):
        try:
            return json.loads(path.read_text())
        except FileNotFoundError:
            sys.exit(f"error: no run {run_id} ({path})")
        except json.JSONDecodeError:
            time.sleep(0.2)
    sys.exit(f"error: cannot read {path}")


def say(text: str) -> None:
    print(f"{time.strftime('%H:%M')} {text}", flush=True)


def short(text, limit: int = 200) -> str:
    text = " ".join(str(text or "").split())
    return text if len(text) <= limit else text[: limit - 1] + "…"


# ---------------------------------------------------------------- start

def start(args: list[str]) -> None:
    if not args or args[0] not in ("run", "resume"):
        sys.exit("usage: swarmctl.py start run <swarm run args> | start resume <run-id> [prompt]")
    swarm = find("swarm", str(Path.home() / ".cargo" / "bin" / "swarm"))
    resume_id = None
    if args[0] == "resume":
        if len(args) < 2:
            sys.exit("usage: swarmctl.py start resume <run-id> [prompt]")
        resume_id = args[1]
        name = session(resume_id)
        if meta(resume_id).get("status") == "running" and has_session(name):
            sys.exit(f"error: run {resume_id} is still running in tmux session {name}")
        if has_session(name):
            tmux("kill-session", "-t", f"={name}")
    else:
        name = f"swarm-starting-{os.getpid()}"

    # The pane stays open after swarm exits, so its output can be read. `cat` swallows
    # anything typed later, so a stray steer message never reaches a shell.
    # On macOS, keep the Mac from idle sleep while the run is live. (Closing the lid on
    # battery still sleeps it.)
    awake = ["/usr/bin/caffeinate", "-i"] if Path("/usr/bin/caffeinate").exists() else []
    script = (
        f"{shlex.join([*awake, swarm, *args])}; echo; "
        f"echo '{EXIT_MARK} This pane stays for reading; Ctrl-C closes it.]'; exec cat >/dev/null"
    )
    command = ["new-session", "-d", "-s", name, "-x", "220", "-y", "60"]
    if os.environ.get("SWARM_HOME"):
        command += ["-e", f"SWARM_HOME={os.environ['SWARM_HOME']}"]
    tmux(*command, script)

    run_id = None
    deadline = time.time() + 120
    while time.time() < deadline:
        text = pane(name)
        found = re.search(r"^run (\S+)\s+·", text, re.M)
        if found:
            run_id = found.group(1)
            break
        if EXIT_MARK in text:
            print(text.strip()[-3000:])
            sys.exit("error: swarm exited before the run started (output above)")
        time.sleep(0.5)
    if run_id is None:
        print(pane(name).strip()[-3000:])
        sys.exit(f"error: no run started within 120 s; inspect with: tmux attach -t {name}")

    final = session(run_id)
    if final != name:
        if has_session(final):
            tmux("kill-session", "-t", f"={final}")
        tmux("rename-session", "-t", f"={name}", final)
    info = meta(run_id)
    print(f"run:      {run_id}")
    print(f"branch:   {info.get('branch')}   (base {str(info.get('base'))[:12]})")
    print(f"worktree: {info.get('worktree')}")
    limits = []
    if info.get("max_minutes"):
        limits.append(f"{info['max_minutes']} min")
    if info.get("max_cost_usd"):
        limits.append(f"${info['max_cost_usd']} API-equivalent")
    print(f"limits:   {', '.join(limits) or 'none'}")
    print(f"tmux:     {final}   (watch live: tmux attach -t {final}; Ctrl-B then D leaves it running)")
    print(f"watch:    python3 -I {Path(__file__).resolve()} watch {run_id}")


# ---------------------------------------------------------------- send / stop

def send(run_id: str, text: str, quiet: bool = False) -> None:
    info = meta(run_id)
    name = session(run_id)
    if info.get("status") != "running" or not has_session(name):
        sys.exit(f"error: run {run_id} is not running (status {info.get('status')}); "
                 f"use: start resume {run_id}")
    text = " ".join(text.split())
    if not text:
        sys.exit("error: empty message")
    tmux("send-keys", "-t", name, "-l", "--", text)
    tmux("send-keys", "-t", name, "Enter")
    if text == "/status":
        time.sleep(1.5)
        lines = [l for l in pane(name, 80).splitlines() if re.search(r"\d+ workers? \(", l)]
        print(lines[-1].strip() if lines else "(no status line yet; read the pane)")
    elif not quiet:
        print(f"sent to {name}: {text}")


def stop(run_id: str) -> None:
    send(run_id, "/stop", quiet=True)
    deadline = time.time() + 180
    while time.time() < deadline:
        status = meta(run_id).get("status")
        if status != "running":
            print(f"stopped: status {status}. Resume with: start resume {run_id}")
            return
        time.sleep(1)
    print(f"still running after 180 s; inspect with: tmux attach -t {session(run_id)}")


# ---------------------------------------------------------------- watch

SUMMARY = re.compile(r'"summary": String\("((?:[^"\\]|\\.)*)"\)')


def describe(line: str) -> None:
    try:
        event = json.loads(line)
    except json.JSONDecodeError:
        return
    src = event.get("src")
    kind = event.get("kind") or event.get("type") or ""
    payload = event.get("payload") or {}
    if src == "swarm":
        worker = event.get("id")
        if kind == "added":
            say(f"worker {worker} started ({event.get('model')}): "
                f"{short(event.get('role') or event.get('task'), 120)}")
        elif kind == "completion":
            status = str(event.get("status", ""))
            word = re.split(r"[\s{(]", status, maxsplit=1)[0]
            if word == "Completed":
                found = SUMMARY.search(status)
                say(f"worker {worker} completed" + (f": {short(found.group(1), 240)}" if found else ""))
            else:
                say(f"worker {worker} {short(status, 300)}")
        elif kind == "limit":
            say(f"limit reached ({event.get('reason')}); coordinator told to wrap up")
        elif "fail" in kind or "error" in kind:
            say(f"worker {worker} {kind}: {short(json.dumps(payload or event), 300)}")
    elif src == "user":
        say(f"steer sent: {short(event.get('steer'), 200)}")
    elif src == "root":
        if kind == "assistant.message":
            say(f"coordinator: {short(payload.get('text'), 400)}")
        elif kind == "run.completed":
            # Each turn logs this twice; only one copy carries the cost.
            cost = payload.get("cost_usd")
            if isinstance(cost, (int, float)):
                say(f"coordinator turn finished (${cost:.2f} API-equivalent)")
        elif "fail" in kind or "error" in kind:
            say(f"coordinator {kind}: {short(json.dumps(payload), 300)}")


def watch(run_id: str, from_start: bool) -> None:
    folder = runs_dir() / run_id
    events = folder / "events.jsonl"
    meta(run_id)
    position = 0 if from_start or not events.exists() else events.stat().st_size
    pending = ""
    seen_running = False
    quiet_since = None
    began = time.time()
    say(f"watching {run_id} (status {meta(run_id).get('status')})")
    while True:
        if events.exists():
            with events.open("rb") as handle:
                handle.seek(position)
                chunk = handle.read()
            position += len(chunk)
            pending += chunk.decode("utf-8", "replace")
            *lines, pending = pending.split("\n")
            for line in lines:
                describe(line)
        status = meta(run_id).get("status")
        if status == "running":
            seen_running = True
            quiet_since = None
        elif seen_running or (time.time() - began > 15 and not has_session(session(run_id))):
            quiet_since = quiet_since or time.time()
            if time.time() - quiet_since > 4:
                reports = sorted(folder.glob("report-*.md"), key=lambda p: p.stat().st_mtime)
                say(f"run ended: status {status}"
                    + (f"; report {reports[-1]}" if reports else ""))
                return
        time.sleep(1)


# ---------------------------------------------------------------- list

def list_runs() -> None:
    names = tmux("list-sessions", "-F", "#{session_name}", check=False).stdout.split()
    live = [n for n in names if n.startswith("swarm-")]
    print("tmux sessions: " + (", ".join(live) if live else "none"), flush=True)
    subprocess.run([find("swarm", str(Path.home() / ".cargo" / "bin" / "swarm")), "runs"])


def main() -> None:
    args = sys.argv[1:]
    if not args or args[0] in ("-h", "--help"):
        print(__doc__)
        return
    command, rest = args[0], args[1:]
    if command == "start":
        start(rest)
    elif command == "send" and len(rest) >= 2:
        send(rest[0], " ".join(rest[1:]))
    elif command == "stop" and len(rest) == 1:
        stop(rest[0])
    elif command == "watch" and rest:
        watch(rest[0], "--from-start" in rest[1:])
    elif command == "list":
        list_runs()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
