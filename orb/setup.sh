#!/bin/sh
# Set up swarm in an Amp orb (Linux). Use it as a project's Pre-setup Script in Amp
# (Project Settings -> Orb), so every orb of that project can run /swarm:
#
#   curl -fsSL https://raw.githubusercontent.com/da-bao-jian/nanocode-agent/amp-orb/orb/setup.sh | sh
#
# Logins come from your personal Amp secrets CLAUDE_CODE_OAUTH_TOKEN and CODEX_ACCESS_TOKEN.
# Amp caches the orb snapshot after setup, so the build runs once per project, not per thread.
set -eu

REPO="${SWARM_REPO:-https://github.com/da-bao-jian/nanocode-agent}"
BRANCH="${SWARM_BRANCH:-amp-orb}"
DIR="$HOME/dev/nanocode-agent"

if ! command -v tmux >/dev/null 2>&1; then
    if command -v sudo >/dev/null 2>&1; then SUDO=sudo; else SUDO=; fi
    $SUDO apt-get update -qq && $SUDO apt-get install -y -qq tmux
fi
if ! command -v cargo >/dev/null 2>&1; then
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
export PATH="$HOME/.cargo/bin:$PATH"

if [ -d "$DIR/.git" ]; then
    git -C "$DIR" fetch -q origin "$BRANCH" && git -C "$DIR" checkout -q -B "$BRANCH" FETCH_HEAD
else
    mkdir -p "$(dirname "$DIR")"
    git clone -q --branch "$BRANCH" "$REPO" "$DIR"
fi
"$DIR/install.sh"
