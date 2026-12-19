#!/usr/bin/env bash
# Native C conformance check for the Linux development host.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
target=$(realpath -m -- "${CARGO_TARGET_DIR:-target}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo build --locked --release -p island-core --example replay
cargo build --locked --release -p ochre-mobile --lib
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror \
  -I crates/mobile/include crates/mobile/tests/replay.c \
  "$target/release/libochre_mobile.a" -ldl -lpthread -lm -o "$work/replay-c"
"$work/replay-c" >"$work/foreign.save"
"$target/release/examples/replay" --bytes >"$work/direct.save"
cmp "$work/foreign.save" "$work/direct.save"
printf 'Mobile C ABI replay matches the native Rust snapshot (%s bytes).\n' "$(wc -c <"$work/direct.save")"
