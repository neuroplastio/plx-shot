#!/bin/sh
# Publishes out/ (build.sh), a signed build of HEAD, to Shot's engram channel,
# plx/plugins/shot on the dev track. A commit already published is left as it
# is, and no build expires: an older plx may need an older one.
#
#   scripts/release/publish.sh --dir D KEYFILE HISTORY
#
# It writes into directory D, signed with a key file, and nothing leaves this
# machine. HISTORY is the list of the releases still offered,
# plx.history.json, which plx's tools/pluginrepo writes. plx.plugin.json goes
# beside it. ENGRAM is the engram to run, engram by default.
#
# This script only publishes into a local repository.
set -eu
[ "${1:-}" = --dir ] && [ $# = 4 ] || {
  echo "usage: publish.sh --dir D KEYFILE HISTORY; there are no releases yet (README.md)" >&2
  exit 2
}
dir=$(realpath -m "$2") key=$(realpath "$3") history=$(realpath "$4")
cd "$(dirname "$0")/../.."
[ -z "$(git status --porcelain)" ] || {
  echo "publish.sh: the checkout has changes, so out/ isn't HEAD's" >&2
  exit 1
}
commit=$(git rev-parse HEAD)
set --
for platform in $(jq -r '.platforms[]' plx.plugin.json); do
  name=$(echo "$platform" | tr / _)
  scripts/release/check.sh "$name"
  set -- "$@" "plx-shot/$platform=out/plx-shot_$name.tar.gz"
done
# engram stores a file by its name.
cp plx.plugin.json out/plx.plugin.json
[ "$history" -ef out/plx.history.json ] || cp "$history" out/plx.history.json
"${ENGRAM:-engram}" publish --dir "$dir" --key-file "$key" \
  --project plx/plugins/shot --channel dev \
  --commit "$commit" --version "$(scripts/release/name.sh)" \
  --time "$(git show -s --format=%cI "$commit")" "$@" \
  plx.plugin.json/any/any=out/plx.plugin.json plx.history.json/any/any=out/plx.history.json
