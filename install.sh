#!/bin/sh
# Install `swarm` and the /swarm command for Claude Code on this machine.
# Run it again after `git pull` to update both.
set -eu
cd "$(dirname "$0")"

missing=""
for tool in cargo git python3 tmux; do
    command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
    echo "missing:$missing"
    echo "  Rust: https://rustup.rs   tmux: brew install tmux"
    exit 1
fi
[ "$(uname)" = Darwin ] || echo "warning: only tested on macOS; elsewhere run swarm with --no-sandbox"

cargo install --path . --locked
mkdir -p "$HOME/.claude/skills/swarm"
cp skill/SKILL.md skill/swarmctl.py "$HOME/.claude/skills/swarm/"
chmod +x "$HOME/.claude/skills/swarm/swarmctl.py"
echo "installed: $HOME/.cargo/bin/swarm and $HOME/.claude/skills/swarm (/swarm)"

# swarm uses your existing Claude Code and Codex CLI logins.
if [ "$(uname)" = Darwin ]; then
    security find-generic-password -s "Claude Code-credentials" >/dev/null 2>&1 \
        || echo "next: sign in to Claude Code (run claude, then /login)"
elif [ ! -f "$HOME/.claude/.credentials.json" ]; then
    echo "next: sign in to Claude Code (run claude, then /login)"
fi
[ -f "$HOME/.codex/auth.json" ] || echo "next: sign in to the Codex CLI (run codex login)"
case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) echo "next: add ~/.cargo/bin to your PATH" ;;
esac
