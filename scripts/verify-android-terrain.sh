#!/usr/bin/env bash
# Host-only offscreen shader and mesh test, without an Android runtime.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
mkdir -p -- "${CARGO_TARGET_DIR:-target}"
target="$(cd -- "${CARGO_TARGET_DIR:-target}" && pwd -P)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
cargo build --locked --release -p ochre-mobile --lib
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Werror -I crates/mobile/include \
  clients/android/tests/terrain_frame.c "$target/release/libochre_mobile.a" \
  -lEGL -lGLESv2 -ldl -lpthread -lm -o "$work/terrain"
raw=clients/android/app/res/raw
env EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 "$work/terrain" \
  "$raw/terrain_vert.glsl" "$raw/terrain_frag.glsl"
