#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
[[ $# == 1 && $1 == /* && $1 == *.app && ! -e $1 ]] ||
  { echo "Pass an absolute, unused .app output path." >&2; exit 2; }
app=$1
sdk=$(xcrun --sdk iphonesimulator --show-sdk-path)
case "$(uname -m)" in
  arm64) rust_target=aarch64-apple-ios-sim; swift_target=arm64-apple-ios17.0-simulator ;;
  x86_64) rust_target=x86_64-apple-ios; swift_target=x86_64-apple-ios17.0-simulator ;;
  *) echo "Unsupported macOS host architecture" >&2; exit 2 ;;
esac
export SDKROOT="$sdk"
shader_build=$(mktemp -d)
trap 'rm -rf -- "$shader_build"' EXIT
if ! xcrun --sdk iphonesimulator metal -mios-simulator-version-min=17.0 \
    -c clients/ios/App/Island.metal -o "$shader_build/Island.air" ||
   ! xcrun --sdk iphonesimulator metal "$shader_build/Island.air" -o "$shader_build/Island.metallib"; then
  echo "Could not build Island.metallib; check the selected Xcode Metal Toolchain." >&2
  exit 1
fi
test -s "$shader_build/Island.metallib"
printf 'iOS simulator Metal library: %s bytes\n' "$(wc -c < "$shader_build/Island.metallib" | tr -d ' ')"
cargo build --locked --release -p ochre-mobile --target "$rust_target"
lib="${CARGO_TARGET_DIR:-target}/$rust_target/release/libochre_mobile.a"
mkdir -- "$app"
cp clients/ios/App/Info.plist "$shader_build/Island.metallib" "$app/"
xcrun --sdk iphonesimulator swiftc -swift-version 6 -O -target "$swift_target" -sdk "$sdk" \
  -I crates/mobile/include clients/ios/App/OchreReach.swift clients/ios/Sources/*.swift \
  "$lib" -framework SwiftUI -framework MetalKit -framework UIKit -o "$app/OchreReach"
codesign --force --sign - "$app"
