#!/bin/sh
# Set up swarm and nanoclimb in an Amp orb (Linux). Use it as a project's Pre-setup Script in Amp
# (Project Settings -> Orb), so every orb of that project can run /swarm and /nanoclimb:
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

# Install the prebuilt binary for this commit, or compile it without optimizations when there
# is none. A warm snapshot that already has this commit only refreshes the skill files.
if [ -x "$HOME/.cargo/bin/swarm" ] && [ "$(cat "$marker" 2>/dev/null)" = "$commit" ]; then
    SWARM_BIN="$HOME/.cargo/bin/swarm" "$DIR/install.sh"
else
    tmp=$(mktemp -d)
    url="$REPO/releases/download/orb/swarm-$commit-x86_64-unknown-linux-gnu.xz"
    if [ "$(uname -m)" = x86_64 ] && command -v xz >/dev/null 2>&1 \
        && curl -fsSL --retry 2 --max-time 120 "$url" | xz -dc > "$tmp/swarm" 2>/dev/null \
        && chmod +x "$tmp/swarm" && "$tmp/swarm" --help >/dev/null 2>&1; then
        echo "swarm: downloaded prebuilt binary for $commit"
        SWARM_BIN="$tmp/swarm" "$DIR/install.sh"
    else
        echo "swarm: no prebuilt binary for $commit; compiling (debug)"
        if ! command -v cargo >/dev/null 2>&1; then
            curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
        fi
        # No debug info: it would make the binary ~900 MB and slow the build.
        CARGO_PROFILE_DEV_DEBUG=0 SWARM_DEBUG=1 "$DIR/install.sh"
    fi
    rm -rf "$tmp"
    echo "$commit" > "$marker"
fi
# Without rustup nothing adds ~/.cargo/bin to shell profiles, so also link swarm into a
# directory that is always on PATH.
if [ "$(id -u)" = 0 ]; then SUDO=; else SUDO=sudo; fi
$SUDO ln -sf "$HOME/.cargo/bin/swarm" /usr/local/bin/swarm 2>/dev/null || true

# nanoclimb is separate, so a failed download leaves swarm working.
"$DIR/nanoclimb/install.sh" || echo "nanoclimb: not installed (see above); swarm is not affected"
