#!/bin/sh
# Writes the licences of what a plx-shot binary holds into a directory: its
# own, its fonts', and a directory for each crate, with CRATES.txt listing
# them all.
#
#   scripts/release/licenses.sh <dir>
set -eu
cd "$(dirname "$0")/../.."
dir=$1
rm -rf "$dir/fonts" "$dir/crates"
mkdir -p "$dir/fonts" "$dir/crates"
cp LICENSE "$dir/LICENSE"
cp deps/hotty-blitz/crates/hotty-blitz/fonts/*.txt "$dir/fonts/"
{
  echo 'The crates plx-shot is built from: name, version, licence, source.'
  echo 'Those marked "patched" are built from the source and the patches in'
  echo 'https://github.com/neuroplastio/hotty-blitz.'
  echo
} > "$dir/CRATES.txt"
cargo metadata --format-version 1 --locked |
  jq -r '(.resolve.nodes | map(.id)) as $used | .packages[]
    | select(.id as $id | $used | index($id))
    | [.name, .version, (.license // "see its files"),
       (if .source then (.repository // .source) else "patched" end), .manifest_path] | @tsv' |
  sort | while IFS="$(printf '\t')" read -r name version license source manifest; do
    [ "$name" != plx-shot ] || continue
    echo "$name $version  $license  $source" >> "$dir/CRATES.txt"
    for f in "${manifest%/*}"/LICEN[SC]E* "${manifest%/*}"/COPYING* "${manifest%/*}"/NOTICE* "${manifest%/*}"/UNLICENSE*; do
      [ -f "$f" ] || continue
      mkdir -p "$dir/crates/$name-$version"
      # A crate may keep its own for its owner alone.
      install -m 644 "$f" "$dir/crates/$name-$version/"
    done
  done
