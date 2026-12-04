#!/bin/sh
# Install `swarm` and the /swarm skill on this machine (macOS, or Linux such as an Amp orb).
# Run it again after `git pull` to update both.
set -eu
cd "$(dirname "$0")"

missing=""
for tool in cargo git python3 tmux; do
    command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
    echo "missing:$missing"
    echo "  Rust: https://rustup.rs   tmux: brew install tmux (macOS) or apt-get install tmux"
    exit 1
fi
[ "$(uname)" = Darwin ] || echo "note: no Seatbelt sandbox on $(uname); runs use the machine itself as the boundary"

cargo install --path . --locked
mkdir -p "$HOME/.claude/skills/swarm"
cp skill/SKILL.md skill/swarmctl.py "$HOME/.claude/skills/swarm/"
chmod +x "$HOME/.claude/skills/swarm/swarmctl.py"
echo "installed: $HOME/.cargo/bin/swarm and $HOME/.claude/skills/swarm (/swarm)"

# Logins. Long-lived tokens (CLAUDE_CODE_OAUTH_TOKEN, CODEX_ACCESS_TOKEN) win; they never
# refresh, so many machines can share them. Otherwise swarm uses the Claude Code and Codex
# CLI logins on this machine.
if [ -z "${CLAUDE_CODE_OAUTH_TOKEN:-}" ] && [ -z "${ANTHROPIC_API_KEY:-}" ]; then
    if [ "$(uname)" = Darwin ]; then
        security find-generic-password -s "Claude Code-credentials" >/dev/null 2>&1 \
            || echo "next: sign in to Claude Code (run claude, then /login), or set CLAUDE_CODE_OAUTH_TOKEN"
    elif [ ! -f "$HOME/.claude/.credentials.json" ]; then
        echo "next: set CLAUDE_CODE_OAUTH_TOKEN (from \`claude setup-token\`)"
    fi
fi
if [ -z "${CODEX_ACCESS_TOKEN:-}" ] && [ -z "${OPENAI_API_KEY:-}" ] && [ ! -f "$HOME/.codex/auth.json" ]; then
    echo "next: set CODEX_ACCESS_TOKEN (a ChatGPT access token, at-...), or run codex login"
fi
case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) echo "next: add ~/.cargo/bin to your PATH" ;;
esac
