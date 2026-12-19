#!/usr/bin/env bash
# Host-side conformance only; does not build or run an iOS app.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
if [[ $# != 0 && ( $# != 2 || $1 != --edit-save-fixture || ! -d $2 ) ]]; then
  echo "Usage: $0 [--edit-save-fixture existing-empty-directory]" >&2
  exit 2
fi
target="$(realpath "${CARGO_TARGET_DIR:-target}" 2>/dev/null || true)"
if [[ -z $target || ! -d $target ]]; then
  mkdir -p -- "${CARGO_TARGET_DIR:-target}"
  target="$(cd -- "${CARGO_TARGET_DIR:-target}" && pwd -P)"
fi
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
cargo build --locked --release -p ochre-mobile --lib
cargo build --locked --release -p island-core --example replay
# macOS ships Bash 3.2, which treats an empty array as unset under nounset.
compile=(swiftc -swift-version 6 -warnings-as-errors -O -module-cache-path "$work/modules"
  -I crates/mobile/include clients/ios/Sources/*.swift clients/ios/Tests/Replay.swift
  "$target/release/libochre_mobile.a")
if [[ $(uname -s) == Linux ]]; then
  compile+=(-ldl -lpthread -lm)
fi
"${compile[@]}" -o "$work/replay-swift"
"$work/replay-swift" >"$work/swift.save"
"$target/release/examples/replay" --bytes >"$work/rust.save"
cmp "$work/swift.save" "$work/rust.save"
printf 'Swift replay matches all %s bytes of the native Rust snapshot.\n' "$(wc -c <"$work/rust.save")"
if [[ $# == 2 ]]; then
  "$work/replay-swift" --edit-save-fixture "$2"
fi
