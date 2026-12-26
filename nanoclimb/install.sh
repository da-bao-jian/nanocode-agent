#!/bin/sh
# Install nanoclimb, the nanocode command it drives, and the /nanoclimb skill.
# orb/setup.sh runs this in every orb. On a Mac, run it by hand; it compiles both tools.
#
# The tools go to ~/.nanoclimb/bin, not on PATH, so agents reach them only through climbctl.py,
# which asks for the user's approval. The two revisions are pinned together: nanoclimb needs
# `nanocode exec --direct-tools`, which the older nanocode that swarm is built on does not have.
set -eu
cd "$(dirname "$0")"

CLIMB_REV=bd6ecb14aca9bb7cc5e2dcb43de90c0e142b0b43
CLIMB_SHA=6ae434b002e90bcbe3854ed4019651bce35466061f11dddaa3321517851fbdc8
CLIMB_URL=https://github.com/da-bao-jian/nanocode-agent/releases/download/orb/nanoclimb-$CLIMB_REV-x86_64-unknown-linux-musl.xz
NANOCODE_REV=7fa43017566087ec9094e8261736c372b054ae17
NANOCODE_SHA=c39e0f1634530084e981aec09e4d9f578fab852598e22a049b9178a64fae646b
NANOCODE_URL=https://github.com/nanocodexyz/nanocode/releases/download/nanocode-cli-7fa4301/nanocode-x86_64-unknown-linux-gnu.gz

dir="$HOME/.nanoclimb"
mkdir -p "$dir/bin"

fetch() { # url sha256 unpack-command name
    curl -fsSL --retry 2 --max-time 120 "$1" -o "$tmp/$4.packed"
    echo "$2  $tmp/$4.packed" | sha256sum -c --quiet -
    $3 < "$tmp/$4.packed" > "$tmp/$4"
    install -m 755 "$tmp/$4" "$dir/bin/$4"
}

if [ "$(cat "$dir/bin/.revisions" 2>/dev/null)" != "$CLIMB_REV $NANOCODE_REV" ]; then
    if [ "$(uname -sm)" = "Linux x86_64" ]; then
        tmp=$(mktemp -d)
        trap 'rm -rf "$tmp"' EXIT
        fetch "$CLIMB_URL" "$CLIMB_SHA" "xz -dc" nanoclimb
        fetch "$NANOCODE_URL" "$NANOCODE_SHA" "gunzip -c" nanocode
    else
        cargo install --locked --root "$dir" --git https://github.com/paradigmxyz/nanoclimb --rev "$CLIMB_REV" nanoclimb
        cargo install --locked --root "$dir" --git https://github.com/nanocodexyz/nanocode --rev "$NANOCODE_REV" nanocode-cli
    fi
    echo "$CLIMB_REV $NANOCODE_REV" > "$dir/bin/.revisions"
fi

skill="$HOME/.claude/skills/nanoclimb"
mkdir -p "$skill"
cp SKILL.md climbctl.py "$skill/"
echo "installed: nanoclimb and nanocode in $dir/bin, and $skill (/nanoclimb)"
