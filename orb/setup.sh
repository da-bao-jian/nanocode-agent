#!/bin/sh
# Set up swarm in an Amp orb (Linux). Use it as a project's Pre-setup Script in Amp
# (Project Settings -> Orb), so every orb of that project can run /swarm:
#
#   curl -fsSL https://raw.githubusercontent.com/da-bao-jian/nanocode-agent/amp-orb/orb/setup.sh | sh
#
# Logins come from your personal Amp secrets CLAUDE_CODE_OAUTH_TOKEN and CODEX_ACCESS_TOKEN.
# Amp caches the orb snapshot after setup, so the build runs once per project, not per thread.
#
# swarm comes prebuilt from the "orb" release (.github/workflows/orb-binary.yml), matching the
# checked-out commit. When there is none yet, it is compiled without optimizations (~2 min).
set -eu

REPO="${SWARM_REPO:-https://github.com/da-bao-jian/nanocode-agent}"
BRANCH="${SWARM_BRANCH:-amp-orb}"
DIR="$HOME/dev/nanocode-agent"
export PATH="$HOME/.cargo/bin:$PATH"

if ! command -v tmux >/dev/null 2>&1; then
    if command -v sudo >/dev/null 2>&1; then SUDO=sudo; else SUDO=; fi
    $SUDO apt-get update -qq && $SUDO apt-get install -y -qq tmux
fi

if [ -d "$DIR/.git" ]; then
    git -C "$DIR" fetch -q origin "$BRANCH" && git -C "$DIR" checkout -q -B "$BRANCH" FETCH_HEAD
else
    mkdir -p "$(dirname "$DIR")"
    git clone -q --branch "$BRANCH" "$REPO" "$DIR"
fi
commit=$(git -C "$DIR" rev-parse HEAD)
marker="$HOME/.cargo/bin/.swarm-commit"

# Already installed for this commit (warm snapshot): only refresh the skill files.
if [ -x "$HOME/.cargo/bin/swarm" ] && [ "$(cat "$marker" 2>/dev/null)" = "$commit" ]; then
    SWARM_BIN="$HOME/.cargo/bin/swarm" "$DIR/install.sh"
    exit 0
fi

bin=""
if [ "$(uname -m)" = x86_64 ] && command -v xz >/dev/null 2>&1; then
    tmp=$(mktemp -d)
    url="$REPO/releases/download/orb/swarm-$commit-x86_64-unknown-linux-gnu.xz"
    if curl -fsSL --retry 2 --max-time 120 "$url" | xz -dc > "$tmp/swarm" 2>/dev/null \
        && chmod +x "$tmp/swarm" && "$tmp/swarm" --help >/dev/null 2>&1; then
        bin="$tmp/swarm"
        echo "swarm: downloaded prebuilt binary for $commit"
    else
        echo "swarm: no prebuilt binary for $commit; compiling (debug)"
        rm -rf "$tmp"
    fi
fi

if [ -n "$bin" ]; then
    SWARM_BIN="$bin" "$DIR/install.sh"
    rm -rf "$tmp"
else
    if ! command -v cargo >/dev/null 2>&1; then
        curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
    fi
    SWARM_DEBUG=1 "$DIR/install.sh"
fi
echo "$commit" > "$marker"
