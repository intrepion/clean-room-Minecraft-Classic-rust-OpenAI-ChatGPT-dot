#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
target_dir="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release --target wasm32-unknown-unknown -p island-browser
mkdir -p web/public
cp -- "$target_dir/wasm32-unknown-unknown/release/island_browser.wasm" web/public/game.wasm
npm --prefix web ci
npm --prefix web run build
