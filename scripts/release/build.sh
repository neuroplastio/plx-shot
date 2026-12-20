#!/bin/sh
# Builds plx-shot for each platform it is published for, into
# out/plx-shot_<os>_<arch>.tar.gz, each archive holding the binary and the
# licences of what is in it.
#
#   PLX_SHOT_VERSION=26.12.11-dev.149c6d0 scripts/release/build.sh [platform …]
#
# The platforms are plx.plugin.json's: linux_amd64, linux_arm64 and
# darwin_arm64. zig links each: the Linux ones against glibc 2.31 (2020),
# whatever the machine that builds them has, and the Mac's against stubs of its
# libraries. It runs on Linux, with rustup, mise and jq. deps.sh has been run.
set -eu
: "${PLX_SHOT_VERSION:?the name the build calls itself (scripts/release/name.sh)}"
cd "$(dirname "$0")/../.."
RUST=$(sed -n 's/^rust = .*version = "\([0-9.]*\)".*/\1/p' mise.toml)
export PLX_SHOT_VERSION

mkdir -p out
scripts/release/licenses.sh "$PWD/target/licenses"
for platform in ${*:-$(jq -r '.platforms[] | sub("/"; "_")' plx.plugin.json)}; do
  case $platform in
    linux_amd64) triple=x86_64-unknown-linux-gnu glibc=.2.31 ;;
    linux_arm64) triple=aarch64-unknown-linux-gnu glibc=.2.31 ;;
    darwin_arm64)
      triple=aarch64-apple-darwin glibc=
      stubs=$PWD/target/darwin-stubs
      scripts/release/darwin-stubs.sh "$stubs"
      export MACOSX_DEPLOYMENT_TARGET=11.0 SDKROOT=
      export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=$PWD/scripts/release/darwin-cc.sh
      export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-Clink-arg=-L$stubs -Clink-arg=-F$stubs"
      ;;
    *) echo "build.sh: no platform $platform" >&2; exit 2 ;;
  esac
  rustup -q target add --toolchain "$RUST" "$triple"
  mise exec zig@0.17.0 github:rust-cross/cargo-zigbuild@0.24.1 -- \
    cargo zigbuild --release --locked --target "$triple$glibc"
  tar --owner=0 --group=0 --numeric-owner --sort=name --mtime="$(git show -s --format=@%ct)" \
    -czf "out/plx-shot_$platform.tar.gz" \
    -C "$PWD/target/$triple/release" plx-shot -C "$PWD/target" licenses
  scripts/release/check.sh "$platform"
done
ls -l out
