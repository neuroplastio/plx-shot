#!/bin/sh
# What a build of a commit calls itself: the commit's date, UTC, and its
# first seven digits, on the dev channel.
#
#   scripts/release/name.sh [REV]     26.12.11-dev.149c6d0
set -eu
rev=${1:-HEAD}
printf '%s-dev.%s\n' \
  "$(TZ=UTC git show -s --date=format-local:%y.%m.%d --format=%cd "$rev")" \
  "$(git rev-parse --short=7 "$rev")"
