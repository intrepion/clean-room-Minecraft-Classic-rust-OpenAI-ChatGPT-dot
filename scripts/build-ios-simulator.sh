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
cargo build --locked --release -p ochre-mobile --target "$rust_target"
lib="${CARGO_TARGET_DIR:-target}/$rust_target/release/libochre_mobile.a"
mkdir -- "$app"
cp clients/ios/App/Info.plist clients/ios/App/Island.metal "$app/"
# Pass a single explicit define; Bash 3.2 under nounset cannot expand an empty array.
probe_define=OCHRE_IOS_STANDARD
if [[ ${OCHRE_IOS_RESTORE_PROBE:-0} == 1 ]]; then
  probe_define=OCHRE_IOS_RESTORE_PROBE
  /usr/libexec/PlistBuddy -c 'Add :OchreRestoreProbe bool true' "$app/Info.plist"
fi
xcrun --sdk iphonesimulator swiftc -D "$probe_define" -swift-version 6 -O -target "$swift_target" -sdk "$sdk" \
  -I crates/mobile/include clients/ios/App/OchreReach.swift clients/ios/Sources/*.swift \
  "$lib" -framework SwiftUI -framework MetalKit -framework UIKit -o "$app/OchreReach"
codesign --force --sign - "$app"
