#!/usr/bin/env python3
"""Plan, start, stop and read nanoclimb runs. A run spends model credit, so it has two steps:
`plan` is free and prints a proposal; `start` runs it once the user has said yes to it.

  climbctl.py plan --repo DIR --keep FILE --eval CMD (--min | --max) [options] "goal"
  climbctl.py start <run-id> --approved "<the user's own words>"
  climbctl.py stop <run-id>     stop the run and its workers, keep the best result
  climbctl.py show <run-id>     score before and after, spend, and where the best files are

`start` stays in the foreground and prints one line per event until the run ends.
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

HOME = Path.home() / ".nanoclimb"
CLIMB = HOME / "bin" / "nanoclimb"
NANOCODE = HOME / "bin" / "nanocode"
# nanoclimb's authors found that one session makes most of its progress in the first $15-20.
LEG_USD = 20.0
# Not passed on. Workers run on Claude only: nanoclimb cannot share a ChatGPT login between
# workers safely, and an API key would turn plan usage into real charges.
DROPPED_ENV = ("CODEX_AUTH_JSON", "CODEX_ACCESS_TOKEN", "OPENAI_API_KEY", "ANTHROPIC_API_KEY")


def folder(run_id: str) -> Path:
    path = HOME / "runs" / run_id
    if not (path / "run.json").exists():
        sys.exit(f"error: no run {run_id} in {HOME / 'runs'}")
    return path


def load(run_id: str) -> dict:
    return json.loads((folder(run_id) / "run.json").read_text())


def save(run: dict) -> None:
    path = HOME / "runs" / run["id"] / "run.json"
    draft = path.with_suffix(".tmp")
    draft.write_text(json.dumps(run, indent=2) + "\n")
    draft.replace(path)


def state_dir(run: dict) -> Path:
    return HOME / "runs" / run["id"] / "state"


def say(text: str) -> None:
    print(f"{time.strftime('%H:%M')} {text}", flush=True)


def amount(score: float, run: dict) -> str:
    return f"{score:.6f}".rstrip("0").rstrip(".") + (f" {run['unit']}" if run["unit"] else "")


def better(run: dict, new: float, old: float) -> bool:
    return new < old if run["direction"] == "min" else new > old


def score_best(run: dict) -> dict | None:
    """Score state/best in a clean copy of the folder as it was at plan time."""
    done = subprocess.run(
        [CLIMB, "eval", "--best", "--cd", run["repo"], "--state-dir", state_dir(run)],
        capture_output=True, text=True)
    return json.loads(done.stdout) if done.returncode == 0 else None


# ---------------------------------------------------------------- plan

def plan(args: argparse.Namespace) -> None:
    for tool in (CLIMB, NANOCODE):
        if not tool.exists():
            sys.exit(f"error: {tool} is missing; run ~/dev/nanocode-agent/nanoclimb/install.sh")
    if not args.model.startswith("claude-"):
        sys.exit("error: --model must be a claude-* model")
    if args.budget_usd < 0.25:
        sys.exit("error: nanoclimb starts no session with less than $0.25")
    if args.workers < 1 or args.max_minutes < 1:
        sys.exit("error: --workers and --max-minutes must be at least 1")
    repo = Path(args.repo).resolve()
    words = re.sub(r"[^a-z0-9]+", "-", args.goal.lower()).strip("-").split("-")[:4]
    run = {
        "id": time.strftime("%Y%m%d-%H%M%S-", time.gmtime()) + "-".join(words),
        "status": "planned", "repo": str(repo), "goal": args.goal, "keep": args.keep,
        "eval": args.eval, "direction": args.direction, "unit": args.unit,
        "budget_usd": args.budget_usd, "max_minutes": args.max_minutes,
        "workers": args.workers, "model": args.model,
    }
    path = HOME / "runs" / run["id"]
    path.mkdir(parents=True)
    # All of --keep, --eval and --min/--max are set, so init makes no model call.
    command = [CLIMB, "init", "--cd", repo, "--state-dir", state_dir(run), "--nc", NANOCODE,
               "--eval", args.eval, f"--{args.direction}", "--unit", args.unit,
               "--eval-timeout", str(args.eval_timeout), "--budget-usd", str(args.budget_usd),
               "--leg-usd", str(min(args.budget_usd, LEG_USD))]
    for keep in args.keep:
        command += ["--keep", keep]
    say("scoring the current files 4 times; this takes 4 times as long as one scoring")
    done = subprocess.run([*command, "--", args.goal], capture_output=True, text=True)
    if done.returncode != 0:
        shutil.rmtree(path)
        sys.exit(f"error: the score command does not work in a clean copy of {repo}\n"
                 + done.stderr.strip()[-2000:])
    checks = [score_best(run) for _ in range(3)]
    if None in checks:
        shutil.rmtree(path)
        sys.exit("error: the score command passed once and then failed; make it reliable first")
    scores = [check["score"] for check in checks]
    run["baseline"] = json.loads(done.stdout)["baseline_score"]
    scores.append(run["baseline"])
    save(run)

    size = sum(f.stat().st_size for f in (state_dir(run) / "base").rglob("*")
               if f.is_file() and not f.is_symlink())
    goes = "lower" if args.direction == "min" else "higher"
    print(f"""PROPOSAL {run['id']} (nothing spent yet)
goal:       {args.goal}
score:      {args.eval}   ({goes} is better)
now:        {amount(run['baseline'], run)}; {seconds(checks)} s per scoring
may change: {', '.join(args.keep)}   (in copies; {repo} is not touched)
limits:     ${args.budget_usd:g}, {args.max_minutes} minutes, {args.workers} worker(s) on {args.model}
            the dollar cap can be passed by one model call per worker
billing:    {billing()}
copied:     {size / 1e6:.1f} MB for every scoring, including ignored files""")
    if max(scores) != min(scores):
        print(f"WARNING:    the score is noisy: {amount(min(scores), run)} to "
              f"{amount(max(scores), run)} with no change. nanoclimb keeps lucky scores as "
              "progress. Use a count or a median of many runs before starting.")
    print(f"""
Show the user the score, the files, and the limits, and ask for a yes. After the yes:
  python3 -I {Path(__file__).resolve()} start {run['id']} --approved "<their words>\"""")


def seconds(checks: list[dict]) -> str:
    return f"{max(check['duration_ms'] for check in checks) / 1000:.1f}"


def billing() -> str:
    if os.environ.get("CLAUDE_CODE_OAUTH_TOKEN", "").strip():
        return "Claude plan; the dollars measure usage at API prices and are not charged"
    if os.environ.get("ANTHROPIC_API_KEY", "").strip():
        return "ANTHROPIC_API_KEY; the dollars are REAL CHARGES"
    return "no Claude login; set CLAUDE_CODE_OAUTH_TOKEN before starting"


# ---------------------------------------------------------------- start

def start(run_id: str, approved: str) -> None:
    run = load(run_id)
    if not approved.strip():
        sys.exit("error: --approved needs the user's own words saying yes to this proposal")
    if run["status"] != "planned":
        sys.exit(f"error: run {run_id} already ran (status {run['status']}). One yes covers one "
                 "run: copy its best files into the repo if you want them, then plan again")
    env = {k: v for k, v in os.environ.items() if k not in DROPPED_ENV}
    # Without this, nanocode offers workers tools that pay from a Tempo account.
    env["NANOCODE_NO_TEMPO_TOOLS"] = "true"
    login = folder(run_id) / "login"
    token = os.environ.get("CLAUDE_CODE_OAUTH_TOKEN", "").strip()
    if token:
        # nanocode reads a Claude login only from a file, not from this variable.
        login.mkdir(mode=0o700)
        document = {"claudeAiOauth": {"accessToken": token, "scopes": ["user:inference"],
                                      "expiresAt": int(time.time() + 365 * 86400) * 1000}}
        (login / ".credentials.json").write_text(json.dumps(document))
        env["CLAUDE_CONFIG_DIR"] = str(login)
    elif os.environ.get("ANTHROPIC_API_KEY", "").strip():
        env["ANTHROPIC_API_KEY"] = os.environ["ANTHROPIC_API_KEY"]
    else:
        sys.exit("error: no Claude login; set CLAUDE_CODE_OAUTH_TOKEN (from `claude setup-token`)")

    log = folder(run_id) / "nanoclimb.log"
    with log.open("wb") as out:
        climb = subprocess.Popen(
            [CLIMB, "run", "--cd", run["repo"], "--state-dir", state_dir(run), "--nc", NANOCODE,
             "--model", run["model"], "--workers", str(run["workers"]), "--no-apply",
             "--budget-usd", str(run["budget_usd"])],
            env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=True)
    run.update(status="running", approved=approved, pid=os.getpid(), climb_pid=climb.pid,
               started=time.time())
    save(run)

    def interrupted(*_):
        # Kill first: whoever sent the signal may follow with SIGKILL a second later.
        kill_climb(run)
        finish(run, "stopped")
        sys.exit(0)

    for name in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(name, interrupted)

    say(f"started {run_id}: ${run['budget_usd']:g}, {run['max_minutes']} minutes")
    shown, best = 0, run["baseline"]
    while climb.poll() is None:
        time.sleep(1)
        shown = relay(log, shown)
        event = last_best(run)
        if event and better(run, event["score"], best):
            best = event["score"]
            say(f"new best {amount(best, run)} (${spent(run):.2f} so far)")
        if time.time() - run["started"] > run["max_minutes"] * 60:
            say("time limit reached")
            interrupted()
        # nanoclimb rereads its budget from this file, which a worker could edit.
        if float(json.loads((state_dir(run) / "plan.json").read_text())["total_budget_usd"]) \
                != run["budget_usd"]:
            say("the budget in plan.json changed during the run; stopping")
            interrupted()
    relay(log, shown)
    finish(run, "done" if climb.returncode == 0 else "failed")


def relay(log: Path, shown: int) -> int:
    text = log.read_bytes()[shown:]
    whole = text[: text.rfind(b"\n") + 1]
    for line in whole.decode("utf-8", "replace").splitlines():
        if line.startswith("nanoclimb: "):
            say(line.removeprefix("nanoclimb: ")[:400])
    return shown + len(whole)


def events(run: dict) -> list[dict]:
    path = state_dir(run) / "eval_events.jsonl"
    if not path.exists():
        return []
    text = path.read_text()
    return [json.loads(line) for line in text[: text.rfind("\n") + 1].splitlines()]


def last_best(run: dict) -> dict | None:
    pick = min if run["direction"] == "min" else max
    return pick(events(run), key=lambda event: event["score"], default=None)


def spent(run: dict) -> float:
    """state.json counts finished sessions; the last scoring also counts the open ones."""
    total = json.loads((state_dir(run) / "state.json").read_text())["total_spent_usd"]
    return max([float(total)] + [float(event["pool_live_usd"]) for event in events(run)[-1:]])


# ---------------------------------------------------------------- stop

def processes() -> dict[int, tuple[int, str]]:
    rows = subprocess.run(["ps", "-axo", "pid=,ppid=,stat=,args="], capture_output=True, text=True)
    fields = [row.split(None, 3) for row in rows.stdout.splitlines()]
    return {int(f[0]): (int(f[1]), f[3]) for f in fields if len(f) == 4 and f[2][0] != "Z"}


def session(pid: int) -> int | None:
    try:
        return os.getsid(pid)
    except (ProcessLookupError, PermissionError):
        return None


def kill_climb(run: dict) -> None:
    """Kill nanoclimb and everything it started. It does not stop its own workers when it
    dies, and a worker left behind keeps spending."""
    leader = run["climb_pid"]
    if not any(str(state_dir(run)) in args and session(pid) == leader
               for pid, (_, args) in processes().items()):
        return  # all gone; the number may belong to another program by now
    try:
        os.kill(leader, signal.SIGSTOP)  # start no new worker while the others are found
    except ProcessLookupError:
        pass
    while True:
        alive = processes()
        doomed = {pid for pid in alive if session(pid) == leader}
        while grown := {pid for pid, (parent, _) in alive.items() if parent in doomed} - doomed:
            doomed |= grown
        if not doomed:
            return
        for pid in doomed:
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        time.sleep(0.05)


def finish(run: dict, status: str) -> None:
    """Move the best result into state/best and score it again. A killed session's best is
    only in its scratch folder, and nanoclimb would lose it."""
    for name in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(name, signal.SIG_IGN)
    state = state_dir(run)
    first = state / "incumbent"
    if not first.exists():
        shutil.copytree(state / "best", first)
    found = [(json.loads((state / "state.json").read_text())["incumbent_score"], first)]
    for saved in state.glob("scratch/host-leg-*/best_score.json"):
        try:
            found.append((json.loads(saved.read_text())["score"], saved.parent / "best_candidate"))
        except (json.JSONDecodeError, KeyError):
            pass  # killed while writing it
    found.sort(key=lambda item: item[0], reverse=run["direction"] == "max")
    run["best"] = None
    for _, source in found:
        try:
            for keep in run["keep"]:
                shutil.copyfile(source / keep, state / "best" / keep)
        except FileNotFoundError:
            continue
        if checked := score_best(run):
            run["best"] = checked["score"]
            break
    run.update(status=status, spent_usd=round(spent(run), 4),
               minutes=round((time.time() - run["started"]) / 60, 1))
    save(run)
    shutil.rmtree(folder(run["id"]) / "login", ignore_errors=True)
    shutil.rmtree(state / "scratch", ignore_errors=True)  # holds copies of the login
    say(f"run ended: {status}")
    show(run["id"])


def stop(run_id: str) -> None:
    run = load(run_id)
    if run["status"] != "running":
        sys.exit(f"error: run {run_id} is not running (status {run['status']})")

    def launcher_alive() -> bool:
        return run_id in processes().get(run["pid"], (0, ""))[1]

    if launcher_alive():
        os.kill(run["pid"], signal.SIGTERM)
        while launcher_alive():
            time.sleep(0.5)
        run = load(run_id)
    if run["status"] == "running":  # the launcher was killed before it could clean up
        kill_climb(run)
        finish(run, "stopped")
    else:
        show(run_id)


# ---------------------------------------------------------------- show

def show(run_id: str) -> None:
    run = load(run_id)
    print(f"run:    {run_id} ({run['status']})")
    print(f"goal:   {run['goal']}")
    if run["status"] == "running":
        best = last_best(run)
        print(f"score:  {amount(run['baseline'], run)} -> "
              f"{amount(best['score'], run) if best else 'nothing scored yet'}")
        print(f"spent:  ${spent(run):.2f} of ${run['budget_usd']:g}")
    elif run["status"] != "planned":
        best = "no result passed a second scoring" if run["best"] is None else amount(run["best"], run)
        print(f"score:  {amount(run['baseline'], run)} -> {best}")
        # A killed session reports no cost after its last scoring.
        least = "" if run["status"] == "done" else "at least "
        print(f"spent:  {least}${run['spent_usd']:.2f} of ${run['budget_usd']:g} "
              f"in {run['minutes']:g} minutes")
        state = state_dir(run)
        for keep in run["keep"]:
            print(f"review: diff -u {state / 'base' / keep} {state / 'best' / keep}")
        print(f"log:    {folder(run_id) / 'nanoclimb.log'}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("plan", help="check the score and print a proposal (free)")
    p.add_argument("--repo", required=True, help="smallest folder in which the score command runs")
    p.add_argument("--keep", required=True, action="append",
                   help="file the run may change, relative to --repo (repeatable)")
    p.add_argument("--eval", required=True,
                   help="command that exits 0 only for a correct solution and prints SCORE: <number>")
    way = p.add_mutually_exclusive_group(required=True)
    way.add_argument("--min", dest="direction", action="store_const", const="min")
    way.add_argument("--max", dest="direction", action="store_const", const="max")
    p.add_argument("--unit", default="")
    p.add_argument("--budget-usd", type=float, default=10.0, help="cap for the whole run (default 10)")
    p.add_argument("--max-minutes", type=int, default=120, help="time limit (default 120)")
    p.add_argument("--workers", type=int, default=1, help="parallel workers sharing the cap (default 1)")
    p.add_argument("--model", default="claude-opus-5-5")
    p.add_argument("--eval-timeout", type=int, default=300, help="seconds per scoring (default 300)")
    p.add_argument("goal")
    p = commands.add_parser("start", help="run an approved proposal (spends credit)")
    p.add_argument("run_id")
    p.add_argument("--approved", required=True, help="the user's own words saying yes")
    for name in ("stop", "show"):
        commands.add_parser(name).add_argument("run_id")
    args = parser.parse_args()
    if args.command == "plan":
        plan(args)
    elif args.command == "start":
        start(args.run_id, args.approved)
    elif args.command == "stop":
        stop(args.run_id)
    else:
        show(args.run_id)


if __name__ == "__main__":
    main()
