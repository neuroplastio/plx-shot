#!/bin/sh
# The linker of a Mac build away from a Mac: zig's, given each framework once.
# rustc names one for every crate that links it, zig's linker writes it into
# the binary as often, and macOS does not load a binary that names a library
# twice.
seen=' '
n=$#
while [ "$n" -gt 0 ]; do
  arg=$1 n=$((n - 1))
  shift
  if [ "$arg" = -framework ]; then
    name=$1 n=$((n - 1))
    shift
    case $seen in *" $name "*) continue ;; esac
    seen="$seen$name "
    set -- "$@" -framework "$name"
  else
    set -- "$@" "$arg"
  fi
done
exec cargo-zigbuild zig cc -- -fno-sanitize=all -target aarch64-macos.11.0-none "$@"
