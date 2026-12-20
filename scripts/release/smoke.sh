#!/bin/sh
# Runs a packaged plx-shot on the machine it is for, with nothing of ours but
# the archive: what it says it is, and two pictures.
#
#   sh scripts/release/smoke.sh <archive>
#
# It needs sh, tar, gzip and od, so a bare container does.
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd)
fail() {
  echo "smoke.sh: $1" >&2
  exit 1
}
dir=$(mktemp -d)
trap 'rm -r "$dir"' EXIT
tar -xzf "$1" -C "$dir"
cd "$dir"
shot() { env -i ${as:+"PLX_ENTRYPOINT=$as"} ./plx-shot "$@"; }
as=
shot --version | grep '^plx-shot ' || fail "has no version"
as=manifest
shot > manifest || fail "has no manifest"
for key in id api; do
  value=$(sed -n "s/.*\"$key\": *\"\([^\"]*\)\".*/\1/p" "$here/plx.plugin.json")
  [ -n "$value" ] && LC_ALL=C grep -aqF "$value" manifest || fail "its manifest has another $key than $value"
done
as=
# picture <fixture> <cols> <rows>
picture() {
  shot render "$here/tests/fixtures/$1.vt" "$2" "$3" "$1.png" || fail "doesn't draw $1"
  [ "$(od -An -tx1 -N 8 "$1.png" | tr -d ' \n')" = 89504e470d0a1a0a ] || fail "$1 isn't a PNG"
  [ "$(wc -c < "$1.png")" -gt 5000 ] || fail "$1 is all but empty"
  echo "$1.png: $(wc -c < "$1.png" | tr -d ' ') bytes, cksum $(cksum < "$1.png" | cut -d ' ' -f 1)"
}
picture cells 72 18
picture surfaces 60 20
echo "ran on $(uname -sm)$(ldd --version 2>/dev/null | head -n 1 | sed 's/^/, /')"
