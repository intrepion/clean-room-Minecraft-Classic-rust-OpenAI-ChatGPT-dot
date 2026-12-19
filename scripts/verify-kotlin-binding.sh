#!/usr/bin/env bash
# Linux host conformance, not an Android APK or device run.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
jdk=${JAVA_HOME:-$(dirname -- "$(dirname -- "$(realpath "$(command -v javac)")")")}
mkdir -p -- "${CARGO_TARGET_DIR:-target}"
target="$(cd -- "${CARGO_TARGET_DIR:-target}" && pwd -P)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
cargo build --locked --release -p ochre-mobile --lib
cargo build --locked --release -p island-core --example replay
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Werror -fPIC -shared \
  -I "$jdk/include" -I "$jdk/include/linux" -I crates/mobile/include \
  -Wl,--exclude-libs,ALL -Wl,--no-undefined \
  clients/android/jni/bridge.c "$target/release/libochre_mobile.a" \
  -ldl -lpthread -lm -o "$work/libochre_android.so"
kotlinc -Werror clients/android/src/IslandSession.kt clients/android/tests/Replay.kt -include-runtime -d "$work/replay.jar"
"$jdk/bin/java" -Xcheck:jni --enable-native-access=ALL-UNNAMED -Djava.library.path="$work" -jar "$work/replay.jar" > "$work/kotlin.save"
"$target/release/examples/replay" --bytes > "$work/rust.save"
cmp "$work/kotlin.save" "$work/rust.save"
printf 'Kotlin/JNI replay matches all %s bytes of the native Rust snapshot.\n' "$(wc -c <"$work/rust.save")"
