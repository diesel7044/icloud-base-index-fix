#!/bin/zsh
# One universal executable (Apple silicon arm64 + Intel x86_64).
#
#   CARGO_TARGET_DIR=<repo>/tmp/target zsh scripts/build-universal.sh
#
# Result: $CARGO_TARGET_DIR/universal/<bin name from Cargo.toml>
# CARGO_TARGET_DIR must be set so a build never replaces a binary that is running.
# The x86_64 build gets an rpath to /usr/lib/swift: without it the Intel
# slice can't find libswiftCore.dylib (seen under Rosetta on 2026-12-18).
set -eu
if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
  print -u2 "build-universal: set CARGO_TARGET_DIR"
  exit 2
fi
manifest=${0:A:h:h}/Cargo.toml
bin=$(/usr/bin/sed -n '/^\[\[bin\]\]/,$ {s/^name *= *"\(.*\)"/\1/p;}' "$manifest" | /usr/bin/head -1)
[[ -n $bin ]] || { print -u2 "build-universal: no bin name in Cargo.toml"; exit 2; }
cargo build --release --manifest-path "$manifest" --target aarch64-apple-darwin
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-rpath,/usr/lib/swift" \
  cargo build --release --manifest-path "$manifest" --target x86_64-apple-darwin
out=$CARGO_TARGET_DIR/universal
mkdir -p "$out"
/usr/bin/lipo -create -output "$out/$bin" \
  "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/$bin" \
  "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/$bin"
/usr/bin/lipo -info "$out/$bin"
