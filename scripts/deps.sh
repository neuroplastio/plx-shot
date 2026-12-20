#!/bin/sh
# Checks out what plx-shot builds against, into deps/: hotty-blitz at the
# commit below, and beside it the patched Blitz stack that hotty-blitz's own
# scripts make from its mods/.
#
#   sh scripts/deps.sh
#
# HOTTY_BLITZ_URL names another clone to take hotty-blitz from.
set -eu
REV=4138007   # v0.12.2
URL="${HOTTY_BLITZ_URL:-https://github.com/neuroplastio/hotty-blitz}"
DEPS="$(cd "$(dirname "$0")/.." && pwd)/deps"
HB="$DEPS/hotty-blitz"

mkdir -p "$DEPS"
[ -d "$HB/.git" ] || git clone -q "$URL" "$HB"
git -C "$HB" cat-file -e "$REV^{commit}" 2>/dev/null || git -C "$HB" fetch -q --tags origin
git -C "$HB" -c advice.detachedHead=false checkout -q "$REV"
for s in blitz anyrender parley vello stylo usvg taffy; do
  sh "$HB/scripts/$s-fork.sh"
done
