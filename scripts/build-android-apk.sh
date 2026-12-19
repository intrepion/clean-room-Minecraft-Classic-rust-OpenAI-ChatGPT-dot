#!/usr/bin/env bash
# Build a disposable test-signed APK without Gradle or a project-specific plugin.
set -euo pipefail
if [[ $# != 1 || -e $1 ]]; then
  echo "Usage: $0 path/to/new-ochre-test.apk" >&2
  exit 2
fi
out="$(cd -- "$(dirname -- "$1")" && pwd -P)/$(basename -- "$1")"
cd -- "$(dirname -- "$0")/.."
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:?Set ANDROID_HOME or ANDROID_SDK_ROOT}}"
tools="$sdk/build-tools/37.0.0"
platform="$sdk/platforms/android-37.0/android.jar"
ndk="$sdk/ndk/30.0.16248370"
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) host=linux-x86_64 ;;
  Darwin-arm64|Darwin-x86_64) host=darwin-x86_64 ;;
  *) echo 'Use a supported Android NDK build host or the GitHub APK check.' >&2; exit 2 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
[[ -f "$platform" ]] || { echo "Missing Android SDK platform: $platform" >&2; exit 2; }
for tool in "$tools"/{aapt2,d8,zipalign,apksigner} "$bin"/{clang,llvm-readelf}; do
  [[ -x "$tool" ]] || { echo "Missing Android build tool: $tool" >&2; exit 2; }
done
jdk="${JAVA_HOME:?Set JAVA_HOME to JDK 25}"
kotlin_lib="$(dirname -- "$(dirname -- "$(realpath "$(command -v kotlinc)")")")/lib/kotlin-stdlib.jar"
mkdir -p -- "${CARGO_TARGET_DIR:-target}"
target="$(cd -- "${CARGO_TARGET_DIR:-target}" && pwd -P)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
app=clients/android/app
"$tools/aapt2" compile --dir "$app/res" -o "$work/res.zip"
"$tools/aapt2" link -I "$platform" --manifest "$app/AndroidManifest.xml" \
  --java "$work/generated" -o "$work/unaligned.apk" "$work/res.zip"
mkdir "$work/classes" "$work/dex"
"$jdk/bin/javac" --release 8 -Xlint:-options -d "$work/classes" \
  "$work/generated/com/intrepion/ochrereach/R.java"
kotlinc -Werror -jvm-target 1.8 -classpath "$platform:$work/classes" \
  clients/android/src/IslandSession.kt "$app/MainActivity.kt" -d "$work/classes"
"$jdk/bin/jar" cf "$work/app.jar" -C "$work/classes" .
"$tools/d8" --release --min-api 26 --lib "$platform" --output "$work/dex" \
  "$work/app.jar" "$kotlin_lib"
for pair in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
  triple=${pair%:*}; abi=${pair#*:}
  cargo build --locked --release -p ochre-mobile --lib --target "$triple"
  mkdir -p "$work/dex/lib/$abi"
  "$bin/$triple"26-clang -std=c11 -O2 -Wall -Wextra -Werror -fPIC -shared \
    -I crates/mobile/include -Wl,--exclude-libs,ALL,--no-undefined,--strip-all \
    clients/android/jni/bridge.c "$target/$triple/release/libochre_mobile.a" \
    -ldl -llog -lunwind -ldl -lm -lc -o "$work/dex/lib/$abi/libochre_android.so"
done
(cd "$work/dex"; zip -q -0 -r "$work/unaligned.apk" lib; zip -q -9 "$work/unaligned.apk" classes*.dex)
"$tools/zipalign" -P 16 -f 4 "$work/unaligned.apk" "$work/aligned.apk"
"$jdk/bin/keytool" -genkeypair -keystore "$work/test.p12" -storetype PKCS12 \
  -storepass ochre-test-signing -keypass ochre-test-signing -alias test -keyalg EC \
  -dname 'CN=Ochre Reach disposable test' -validity 7
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass pass:ochre-test-signing \
  --v4-signing-enabled false --out "$work/verified.apk" "$work/aligned.apk"
"$tools/apksigner" verify "$work/verified.apk"
"$tools/zipalign" -c -P 16 -v 4 "$work/verified.apk"
python3 scripts/verify-android-apk.py "$work/verified.apk" "$bin/llvm-readelf"
(set -o noclobber; cat "$work/verified.apk" > "$out")
printf 'Test APK: %s bytes\n' "$(wc -c < "$out")"
