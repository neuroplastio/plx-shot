#!/bin/sh
# Checks what an archive of build.sh's holds, for a platform that need not be
# this one: what it unpacks to, and which machine and libc the binary is for.
# smoke.sh runs it, where it can run.
#
#   scripts/release/check.sh linux_arm64
set -eu
cd "$(dirname "$0")/../.."
platform=$1 archive=out/plx-shot_$1.tar.gz
fail() {
  echo "check.sh: $platform: $1" >&2
  exit 1
}
dir=$(mktemp -d)
trap 'rm -r "$dir"' EXIT
tar -tvzf "$archive" > "$dir/list"
[ "$(grep -c '^-rwxr-xr-x .* plx-shot$' "$dir/list")" = 1 ] || fail "no plx-shot that all can run"
if grep -v '^-rwxr-xr-x .* plx-shot$' "$dir/list" | grep -v '^[-d]r[w-][-x]r-[-x]r-[-x] .* licenses/[^ ]*$'; then
  fail "holds more than plx-shot and licenses/"
fi
for f in LICENSE CRATES.txt fonts/ crates/; do
  grep -q " licenses/$f$" "$dir/list" || fail "has no licenses/$f"
done
tar -xzf "$archive" -C "$dir" plx-shot
elf() { # machine
  LC_ALL=C readelf -h "$dir/plx-shot" | grep -q "Machine: .*$1" || fail "isn't for $1"
  LC_ALL=C readelf -d "$dir/plx-shot" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' > "$dir/needed"
  if grep -vE '^(lib(c|m|dl|rt|pthread|util)\.so\.[0-9]+|ld-linux-.*)$' "$dir/needed"; then
    fail "needs a library besides glibc's"
  fi
  floor=$(LC_ALL=C readelf -V "$dir/plx-shot" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -n 1)
  [ -n "$floor" ] && [ "$(printf '%s\n2.31\n' "$floor" | sort -V | tail -n 1)" = 2.31 ] || fail "needs glibc $floor, past 2.31"
  echo "$platform: $1, glibc $floor or later"
}
case $platform in
  linux_amd64) elf X86-64 ;;
  linux_arm64) elf AArch64 ;;
  darwin_arm64)
    # A 64-bit Mach-O executable for arm64.
    [ "$(od -An -tx1 -N 16 "$dir/plx-shot" | tr -d ' \n')" = cffaedfe0c0000010000000002000000 ] || fail "isn't an arm64 Mac's"
    echo "$platform: Mach-O arm64"
    ;;
  *) fail "no such platform" ;;
esac
